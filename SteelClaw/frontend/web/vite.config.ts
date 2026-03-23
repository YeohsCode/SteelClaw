import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { defineConfig, loadEnv } from 'vite'
import react from '@vitejs/plugin-react'
import tailwindcss from '@tailwindcss/vite'

const __dirname = path.dirname(fileURLToPath(import.meta.url))
const steelclawRoot = path.resolve(__dirname, '../..')

export default defineConfig(({ mode }) => {
  const envSteelclaw = loadEnv(mode, steelclawRoot, '')
  const envLocal = loadEnv(mode, process.cwd(), '')
  const port =
    envLocal.HARNESS_PORT ||
    envSteelclaw.HARNESS_PORT ||
    process.env.HARNESS_PORT ||
    '8180'

  return {
    plugins: [react(), tailwindcss()],
    server: {
      port: 5173,
      proxy: {
        '/api': {
          target: `http://localhost:${port}`,
          changeOrigin: true,
        },
      },
    },
  }
})
