import {defineConfig} from 'vite';
import react from '@vitejs/plugin-react';
import tailwindcss from '@tailwindcss/vite';
import {fileURLToPath} from 'node:url';

// `pnpm dev` proxies the API to a Hato running locally (HATO_PUBLIC_URL=http://localhost:5173).
const hato = 'http://localhost:8080';

export default defineConfig({
	plugins: [react(), tailwindcss()],
	resolve: {alias: {'@': fileURLToPath(new URL('./src', import.meta.url))}},
	build: {outDir: 'dist', emptyOutDir: true, chunkSizeWarningLimit: 700},
	server: {port: 5173, proxy: {'/api': {target: hato, changeOrigin: false}, '/v1': {target: hato, changeOrigin: false}}},
});
