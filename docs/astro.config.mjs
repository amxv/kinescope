import { defineConfig } from "astro/config";
import zuedocs from "zuedocs/astro";

export default defineConfig({
  output: "static",
  site: "https://kinescope.ashray.xyz",
  integrations: [zuedocs()],
  vite: {
    build: {
      // ZueDocs loads Mermaid only on pages with a diagram. Its parser is one file of 650 kB.
      chunkSizeWarningLimit: 700
    }
  }
});
