import { svelte } from '@sveltejs/vite-plugin-svelte'
import tailwindcss from '@tailwindcss/vite'
import { defineConfig } from 'vite'

const server = 'http://localhost:3000'

export default defineConfig({
  plugins: [svelte(), tailwindcss()],
  build: {
    // The content security policy forbids data: fonts and scripts.
    assetsInlineLimit: 0,
    target: 'es2023',
    // Browsers with light-dark(). Its replacement for older ones ignores the mode chosen in the settings.
    cssTarget: ['chrome123', 'firefox120', 'safari17.5'],
  },
  server: { proxy: { '/v1': server, '/auth': server } },
})
