#!/usr/bin/env bash
set -euo pipefail

# ============================================================
# SteelClaw 服务管理脚本
# 用法: ./scripts/steelclaw.sh {start|stop|restart|status|logs|build}
# ============================================================

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
PID_DIR="$PROJECT_ROOT/.pids"
LOG_DIR="$PROJECT_ROOT/.logs"

# Source .env early so port vars are available to all commands
if [[ -f "$PROJECT_ROOT/.env" ]]; then
    while IFS= read -r line; do
        [[ -z "$line" || "$line" == \#* ]] && continue
        export "$line"
    done < "$PROJECT_ROOT/.env"
fi

SERVICES=(steelclaw-harness steelclaw-gateway steelclaw-scheduler)
FRONTEND_DIR="$PROJECT_ROOT/frontend/web"
FRONTEND_PID_FILE="$PID_DIR/frontend-dev.pid"
FRONTEND_LOG_FILE="$LOG_DIR/frontend-dev.log"

RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[0;33m'
CYAN='\033[0;36m'
NC='\033[0m'

mkdir -p "$PID_DIR" "$LOG_DIR"

_log()  { echo -e "${CYAN}[steelclaw]${NC} $*"; }
_ok()   { echo -e "${GREEN}  ✓${NC} $*"; }
_warn() { echo -e "${YELLOW}  ⚠${NC} $*"; }
_err()  { echo -e "${RED}  ✗${NC} $*"; }

_pid_file() { echo "$PID_DIR/$1.pid"; }
_log_file() { echo "$LOG_DIR/$1.log"; }

_read_pid() {
    local pf; pf="$(_pid_file "$1")"
    [[ -f "$pf" ]] && cat "$pf" || echo ""
}

_is_running() {
    local pid; pid="$(_read_pid "$1")"
    [[ -n "$pid" ]] && kill -0 "$pid" 2>/dev/null
}

_port_for() {
    case "$1" in
        steelclaw-harness)   echo "${HARNESS_PORT:-8080}" ;;
        steelclaw-gateway)   echo "${GATEWAY_PORT:-8090}" ;;
        steelclaw-scheduler) echo "${SCHEDULER_PORT:-8091}" ;;
    esac
}

_health_for() {
    case "$1" in
        steelclaw-harness)   echo "/api/v1/auth/me" ;;
        steelclaw-gateway)   echo "/health" ;;
        steelclaw-scheduler) echo "/health" ;;
    esac
}

# ------ build ------
do_build() {
    _log "Building workspace..."
    cd "$PROJECT_ROOT"
    cargo build --workspace 2>&1
    _ok "Build complete"
}

# ------ start ------
do_start_one() {
    local svc="$1"
    if _is_running "$svc"; then
        _warn "$svc already running (pid $(_read_pid "$svc"))"
        return 0
    fi

    local bin="$PROJECT_ROOT/target/debug/$svc"
    if [[ ! -x "$bin" ]]; then
        _log "Binary not found, building $svc..."
        cd "$PROJECT_ROOT"
        cargo build --bin "$svc" 2>&1
    fi

    local logf; logf="$(_log_file "$svc")"
    cd "$PROJECT_ROOT"
    "$bin" >> "$logf" 2>&1 &
    local pid=$!
    echo "$pid" > "$(_pid_file "$svc")"

    sleep 1
    if kill -0 "$pid" 2>/dev/null; then
        _ok "$svc started (pid $pid, port $(_port_for "$svc"), log $logf)"
    else
        _err "$svc failed to start — check $logf"
        return 1
    fi
}

do_start_frontend() {
    if [[ -f "$FRONTEND_PID_FILE" ]]; then
        local pid
        pid=$(cat "$FRONTEND_PID_FILE")
        if kill -0 "$pid" 2>/dev/null; then
            _warn "Frontend dev server already running (pid $pid)"
            return 0
        fi
    fi

    if [[ ! -d "$FRONTEND_DIR/node_modules" ]]; then
        _log "Installing frontend dependencies..."
        cd "$FRONTEND_DIR" && npm install >> "$FRONTEND_LOG_FILE" 2>&1
    fi

    cd "$FRONTEND_DIR"
    npx vite --host >> "$FRONTEND_LOG_FILE" 2>&1 &
    local pid=$!
    echo "$pid" > "$FRONTEND_PID_FILE"

    sleep 2
    if kill -0 "$pid" 2>/dev/null; then
        _ok "Frontend dev server started (pid $pid, port 5173, log $FRONTEND_LOG_FILE)"
    else
        _err "Frontend dev server failed to start — check $FRONTEND_LOG_FILE"
        return 1
    fi
}

do_stop_frontend() {
    if [[ ! -f "$FRONTEND_PID_FILE" ]]; then
        _warn "Frontend dev server not tracked (no pid file)"
        return 0
    fi
    local pid
    pid=$(cat "$FRONTEND_PID_FILE")
    if ! kill -0 "$pid" 2>/dev/null; then
        _warn "Frontend dev server already stopped (stale pid $pid)"
        rm -f "$FRONTEND_PID_FILE"
        return 0
    fi
    kill "$pid" 2>/dev/null
    local waited=0
    while kill -0 "$pid" 2>/dev/null && (( waited < 5 )); do
        sleep 1
        (( waited++ ))
    done
    if kill -0 "$pid" 2>/dev/null; then
        kill -9 "$pid" 2>/dev/null || true
    fi
    rm -f "$FRONTEND_PID_FILE"
    _ok "Frontend dev server stopped (was pid $pid)"
}

do_start() {
    _log "Starting all services..."
    for svc in "${SERVICES[@]}"; do
        do_start_one "$svc"
    done
    do_start_frontend
    echo ""
    do_status
    echo ""
    _log "Access points:"
    echo -e "  Web UI        ${GREEN}http://localhost:5173${NC}"
    echo -e "  Harness API   ${GREEN}http://localhost:$(_port_for steelclaw-harness)${NC}"
    echo -e "  AI Gateway    ${GREEN}http://localhost:$(_port_for steelclaw-gateway)${NC}"
    echo -e "  Scheduler     ${GREEN}http://localhost:$(_port_for steelclaw-scheduler)${NC}"
    echo ""
    echo -e "  Open browser: ${GREEN}http://localhost:5173${NC}"
}

# ------ stop ------
do_stop_one() {
    local svc="$1"
    local pid; pid="$(_read_pid "$svc")"
    if [[ -z "$pid" ]]; then
        _warn "$svc not tracked (no pid file)"
        return 0
    fi
    if ! kill -0 "$pid" 2>/dev/null; then
        _warn "$svc already stopped (stale pid $pid)"
        rm -f "$(_pid_file "$svc")"
        return 0
    fi
    kill "$pid" 2>/dev/null
    # wait up to 5s for graceful shutdown
    local waited=0
    while kill -0 "$pid" 2>/dev/null && (( waited < 5 )); do
        sleep 1
        (( waited++ ))
    done
    if kill -0 "$pid" 2>/dev/null; then
        _warn "$svc did not exit gracefully, sending SIGKILL..."
        kill -9 "$pid" 2>/dev/null || true
    fi
    rm -f "$(_pid_file "$svc")"
    _ok "$svc stopped (was pid $pid)"
}

do_stop() {
    _log "Stopping all services..."
    do_stop_frontend
    for svc in "${SERVICES[@]}"; do
        do_stop_one "$svc"
    done
}

# ------ restart ------
do_restart() {
    do_stop
    echo ""
    do_start
}

# ------ status ------
do_status() {
    _log "Service status:"
    printf "  %-24s %-8s %-8s %-8s\n" "SERVICE" "PID" "PORT" "STATUS"
    printf "  %-24s %-8s %-8s %-8s\n" "-------" "---" "----" "------"
    for svc in "${SERVICES[@]}"; do
        local pid; pid="$(_read_pid "$svc")"
        local port; port="$(_port_for "$svc")"
        if [[ -n "$pid" ]] && kill -0 "$pid" 2>/dev/null; then
            printf "  %-24s %-8s %-8s ${GREEN}%-8s${NC}\n" "$svc" "$pid" "$port" "running"
        elif [[ -n "$pid" ]]; then
            printf "  %-24s %-8s %-8s ${RED}%-8s${NC}\n" "$svc" "$pid" "$port" "dead"
        else
            printf "  %-24s %-8s %-8s ${YELLOW}%-8s${NC}\n" "$svc" "-" "$port" "stopped"
        fi
    done
    # Frontend dev server
    if [[ -f "$FRONTEND_PID_FILE" ]]; then
        local fpid
        fpid=$(cat "$FRONTEND_PID_FILE")
        if kill -0 "$fpid" 2>/dev/null; then
            printf "  %-24s %-8s %-8s ${GREEN}%-8s${NC}\n" "frontend-dev" "$fpid" "5173" "running"
        else
            printf "  %-24s %-8s %-8s ${RED}%-8s${NC}\n" "frontend-dev" "$fpid" "5173" "dead"
        fi
    else
        printf "  %-24s %-8s %-8s ${YELLOW}%-8s${NC}\n" "frontend-dev" "-" "5173" "stopped"
    fi
}

# ------ logs ------
do_logs() {
    local svc="${1:-}"
    if [[ -n "$svc" ]]; then
        local logf; logf="$(_log_file "$svc")"
        if [[ -f "$logf" ]]; then
            tail -f "$logf"
        else
            _err "No log file for $svc"
        fi
    else
        _log "Tailing all logs (Ctrl+C to stop)..."
        tail -f "$LOG_DIR"/*.log
    fi
}

# ------ main ------
usage() {
    cat <<EOF
SteelClaw 服务管理脚本

用法: $0 <command> [service]

Commands:
  start     启动所有服务 (自动编译, 记录 PID)
  stop      停止所有服务 (按 PID 优雅关闭)
  restart   重启所有服务
  status    查看各服务运行状态
  build     编译整个 workspace
  logs      查看日志 (可选指定服务名)

Services:
  steelclaw-harness     Harness Engine (API)
  steelclaw-gateway     AI Gateway
  steelclaw-scheduler   Sandbox Scheduler
  frontend-dev          React SPA dev server (Vite)

Examples:
  $0 start                          # 一键启动全部
  $0 stop                           # 一键停止全部
  $0 restart                        # 一键重启全部
  $0 status                         # 查看状态
  $0 logs                           # 查看所有日志
  $0 logs steelclaw-harness         # 查看 harness 日志
EOF
}

case "${1:-}" in
    start)   do_start ;;
    stop)    do_stop ;;
    restart) do_restart ;;
    status)  do_status ;;
    build)   do_build ;;
    logs)    do_logs "${2:-}" ;;
    -h|--help|help) usage ;;
    *)
        usage
        exit 1
        ;;
esac
