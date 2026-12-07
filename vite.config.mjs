export default {
  esbuild: false,
  build: { target: 'esnext', minify: false, cssMinify: false, rollupOptions: { maxParallelFileOps: 1 } },
  optimizeDeps: { noDiscovery: true, include: [] }
};
