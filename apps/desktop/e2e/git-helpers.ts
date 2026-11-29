/** Git for tests: a repository of a project folder, made with isomorphic-git. */
import * as fs from 'node:fs';
import { readdirSync } from 'node:fs';
import { join, relative, sep } from 'node:path';

import * as git from 'isomorphic-git';

/** Commits every file of a folder (a new repository on the first call). */
export async function commitAll(dir: string, message: string): Promise<string> {
  await git.init({ fs, dir });
  const walk = (folder: string): string[] =>
    readdirSync(folder, { withFileTypes: true }).flatMap((entry) => {
      const path = join(folder, entry.name);
      if (entry.name === '.git') {
        return [];
      }
      return entry.isDirectory() ? walk(path) : [relative(dir, path).split(sep).join('/')];
    });
  for (const filepath of walk(dir)) {
    await git.add({ fs, dir, filepath });
  }
  return git.commit({
    fs,
    dir,
    message,
    author: { name: 'Test', email: 'test@example.com' },
  });
}
