use std::collections::HashMap;

use bollard::container::{
    Config as ContainerConfig, CreateContainerOptions, RemoveContainerOptions, StartContainerOptions,
    StopContainerOptions,
};
use bollard::models::HostConfig;
use bollard::Docker;
use chrono::{DateTime, Utc};
use steelclaw_core::error::AppError;
use tokio::sync::RwLock;
use uuid::Uuid;

const WORKER_IMAGE: &str = "ironclaw-worker:latest";

#[derive(Debug, Clone)]
pub struct SandboxInfo {
    pub id: Uuid,
    pub user_id: Uuid,
    pub container_id: String,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub last_activity: DateTime<Utc>,
    pub job_description: Option<String>,
    pub orchestrator_token: Option<String>,
}

pub struct SandboxPool {
    docker: Option<Docker>,
    sandboxes: RwLock<HashMap<Uuid, SandboxInfo>>,
    max_containers: usize,
    idle_timeout_secs: u64,
    orchestrator_port: u16,
}

impl SandboxPool {
    pub async fn new(
        max_containers: usize,
        idle_timeout_secs: u64,
        orchestrator_port: u16,
    ) -> Result<Self, anyhow::Error> {
        let docker = match Docker::connect_with_local_defaults() {
            Ok(d) => match d.ping().await {
                Ok(_) => Some(d),
                Err(e) => {
                    tracing::warn!(error = %e, "Docker ping failed; scheduler will use mock sandboxes only");
                    None
                }
            },
            Err(e) => {
                tracing::warn!(error = %e, "Docker connect failed; scheduler will use mock sandboxes only");
                None
            }
        };

        Ok(Self {
            docker,
            sandboxes: RwLock::new(HashMap::new()),
            max_containers,
            idle_timeout_secs,
            orchestrator_port,
        })
    }

    fn host_reachable_from_container() -> &'static str {
        if cfg!(target_os = "linux") {
            "172.17.0.1"
        } else {
            "host.docker.internal"
        }
    }

    /// Base URL (scheme + host) reachable from inside a worker container for services on the Docker host.
    pub fn gateway_base_url_for_container(gateway_port: u16) -> String {
        format!(
            "http://{}:{}",
            Self::host_reachable_from_container(),
            gateway_port
        )
    }

    /// Allocate a new sandbox container for a user's job
    pub async fn allocate(
        &self,
        user_id: Uuid,
        job_description: &str,
        upload_dir: Option<String>,
        gateway_url: &str,
        gateway_token: &str,
    ) -> Result<SandboxInfo, AppError> {
        let sandboxes = self.sandboxes.read().await;
        let active = sandboxes
            .values()
            .filter(|s| s.status == "running" || s.status == "creating")
            .count();
        if active >= self.max_containers {
            return Err(AppError::Conflict("max container limit reached".into()));
        }
        drop(sandboxes);

        let sandbox_id = Uuid::new_v4();
        let worker_token = format!("steelclaw-worker-{}", Uuid::new_v4());

        let orchestrator_host = Self::host_reachable_from_container();
        let orchestrator_url = format!(
            "http://{}:{}",
            orchestrator_host, self.orchestrator_port
        );

        let mut env = vec![
            format!("IRONCLAW_WORKER_TOKEN={}", worker_token),
            format!("IRONCLAW_JOB_ID={}", sandbox_id),
            format!("IRONCLAW_ORCHESTRATOR_URL={}", orchestrator_url),
            format!("STEELCLAW_GATEWAY_URL={}", gateway_url),
            format!("STEELCLAW_GATEWAY_TOKEN={}", gateway_token),
        ];

        let mut binds = Vec::new();
        if let Some(ref dir) = upload_dir {
            binds.push(format!("{}:/workspace/uploads:ro", dir));
            env.push("STEELCLAW_UPLOADS=/workspace/uploads".to_string());
        }

        let id_hex = sandbox_id.simple().to_string();
        let short8: String = id_hex.chars().take(8).collect();
        let container_name = format!("steelclaw-sandbox-{short8}");

        let host_config = HostConfig {
            memory: Some(2 * 1024 * 1024 * 1024),
            cpu_shares: Some(1024),
            binds: if binds.is_empty() {
                None
            } else {
                Some(binds)
            },
            ..Default::default()
        };

        let cmd_orchestrator_url = orchestrator_url.clone();
        let config = ContainerConfig {
            image: Some(WORKER_IMAGE.to_string()),
            env: Some(env),
            cmd: Some(vec![
                "worker".to_string(),
                "--job-id".to_string(),
                sandbox_id.to_string(),
                "--orchestrator-url".to_string(),
                cmd_orchestrator_url,
            ]),
            host_config: Some(host_config),
            working_dir: Some("/workspace".to_string()),
            ..Default::default()
        };

        let container_id = if let Some(ref docker) = self.docker {
            match docker
                .create_container(
                    Some(CreateContainerOptions {
                        name: container_name.as_str(),
                        platform: None,
                    }),
                    config,
                )
                .await
            {
                Ok(resp) => {
                    if let Err(e) = docker
                        .start_container(&resp.id, None::<StartContainerOptions<String>>)
                        .await
                    {
                        tracing::warn!(error = %e, "Docker start failed, using mock mode");
                        let _ = docker
                            .remove_container(
                                &resp.id,
                                Some(RemoveContainerOptions {
                                    force: true,
                                    ..Default::default()
                                }),
                            )
                            .await;
                        format!("mock-{short8}")
                    } else {
                        resp.id
                    }
                }
                Err(e) => {
                    tracing::warn!(error = %e, "Docker container creation failed, using mock mode");
                    format!("mock-{short8}")
                }
            }
        } else {
            format!("mock-{short8}")
        };

        let info = SandboxInfo {
            id: sandbox_id,
            user_id,
            container_id: container_id.clone(),
            status: "running".to_string(),
            created_at: Utc::now(),
            last_activity: Utc::now(),
            job_description: Some(job_description.to_string()),
            orchestrator_token: Some(worker_token),
        };

        self.sandboxes.write().await.insert(sandbox_id, info.clone());
        Ok(info)
    }

    pub async fn release(&self, sandbox_id: Uuid) -> Result<(), AppError> {
        let container_id = {
            let mut sandboxes = self.sandboxes.write().await;
            let info = sandboxes
                .get_mut(&sandbox_id)
                .ok_or_else(|| AppError::NotFound("sandbox not found".into()))?;
            let cid = info.container_id.clone();
            info.status = "stopped".to_string();
            cid
        };

        if !container_id.starts_with("mock-") {
            if let Some(ref docker) = self.docker {
                let _ = docker
                    .stop_container(
                        &container_id,
                        Some(StopContainerOptions { t: 10 }),
                    )
                    .await;
                let _ = docker
                    .remove_container(
                        &container_id,
                        Some(RemoveContainerOptions {
                            force: true,
                            ..Default::default()
                        }),
                    )
                    .await;
            }
        }

        Ok(())
    }

    pub async fn heartbeat(&self, sandbox_id: Uuid) -> Result<(), AppError> {
        let mut sandboxes = self.sandboxes.write().await;
        let info = sandboxes
            .get_mut(&sandbox_id)
            .ok_or_else(|| AppError::NotFound("sandbox not found".into()))?;
        info.last_activity = Utc::now();
        Ok(())
    }

    pub async fn list(&self) -> Vec<SandboxInfo> {
        self.sandboxes.read().await.values().cloned().collect()
    }

    pub async fn get(&self, sandbox_id: Uuid) -> Option<SandboxInfo> {
        self.sandboxes.read().await.get(&sandbox_id).cloned()
    }

    pub async fn reap_idle(&self) -> Vec<Uuid> {
        let now = Utc::now();
        let timeout = chrono::Duration::seconds(self.idle_timeout_secs as i64);
        let idle_ids: Vec<Uuid> = {
            let sandboxes = self.sandboxes.read().await;
            sandboxes
                .iter()
                .filter(|(_, s)| s.status == "running" && now - s.last_activity > timeout)
                .map(|(id, _)| *id)
                .collect()
        };

        let mut reaped = Vec::new();
        for id in idle_ids {
            let container_id = {
                let sandboxes = self.sandboxes.read().await;
                sandboxes.get(&id).map(|s| s.container_id.clone())
            };
            if let Some(cid) = container_id {
                if !cid.starts_with("mock-") {
                    if let Some(ref docker) = self.docker {
                        let _ = docker
                            .stop_container(
                                &cid,
                                Some(StopContainerOptions { t: 5 }),
                            )
                            .await;
                        let _ = docker
                            .remove_container(
                                &cid,
                                Some(RemoveContainerOptions {
                                    force: true,
                                    ..Default::default()
                                }),
                            )
                            .await;
                    }
                }
            }
            let mut sandboxes = self.sandboxes.write().await;
            if let Some(info) = sandboxes.get_mut(&id) {
                if info.status == "running" {
                    info.status = "stopped".to_string();
                    reaped.push(id);
                }
            }
        }

        reaped
    }

    #[allow(dead_code)]
    pub async fn active_count(&self) -> usize {
        self.sandboxes
            .read()
            .await
            .values()
            .filter(|s| s.status == "running")
            .count()
    }
}
