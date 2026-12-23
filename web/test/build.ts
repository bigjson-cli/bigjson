import { mkdtemp, readdir, readFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { build } from 'vite';

/** The folder `web/`. */
export const web = fileURLToPath(new URL('..', import.meta.url));

export interface Built {
  /** Every file of the build with its text, by its path with `/`. */
  files: Map<string, string>;
  /** The source files whose code is in the build. */
  sources: string[];
}

/** Builds the pages as `npm run build` does, but into a folder that is then deleted. */
export async function buildPages(): Promise<Built> {
  const outDir = await mkdtemp(join(tmpdir(), 'bigjson-web-'));
  const sources = new Set<string>();
  try {
    await build({
      root: web,
      mode: 'production',
      logLevel: 'error',
      build: { outDir, emptyOutDir: true },
      plugins: [
        {
          name: 'note-sources',
          generateBundle(_, bundle) {
            for (const output of Object.values(bundle)) {
              if (output.type === 'chunk') for (const id of output.moduleIds) sources.add(id);
            }
          },
        },
      ],
    });
    const files = new Map<string, string>();
    for (const entry of await readdir(outDir, { recursive: true, withFileTypes: true })) {
      if (!entry.isFile()) continue;
      const path = join(entry.parentPath, entry.name);
      files.set(path.slice(outDir.length + 1).replaceAll('\\', '/'), await readFile(path, 'utf8'));
    }
    return { files, sources: [...sources].map((id) => id.replaceAll('\\', '/')) };
  } finally {
    await rm(outDir, { recursive: true, force: true });
  }
}
