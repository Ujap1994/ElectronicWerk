/**
 * The Git history of a document file, for the version comparison: the
 * commits that changed it and its content at a commit. Local only (no
 * network, no sign-in), so it works whether GitHub is switched on or not.
 */
import * as fs from 'node:fs';
import { isAbsolute, relative, resolve, sep } from 'node:path';

import * as git from 'isomorphic-git';

import type { FileRevision } from '@shared/api';

/** At most this many commits are listed. */
const DEPTH = 200;

/** The repository folder and the file's path in it, or `null`. */
async function locate(
  root: string,
  file: string,
): Promise<{ dir: string; filepath: string } | null> {
  if (!isAbsolute(root) || isAbsolute(file)) {
    return null;
  }
  const absolute = resolve(root, file);
  if (relative(root, absolute).startsWith('..')) {
    return null;
  }
  let dir: string;
  try {
    dir = await git.findRoot({ fs, filepath: root });
  } catch {
    return null;
  }
  return { dir, filepath: relative(dir, absolute).split(sep).join('/') };
}

/** The commits that changed a file of a project, newest first. */
export async function fileHistory(root: string, file: string): Promise<readonly FileRevision[]> {
  const where = await locate(root, file);
  if (where === null) {
    return [];
  }
  try {
    const commits = await git.log({ fs, dir: where.dir, filepath: where.filepath, depth: DEPTH });
    return commits.map((entry) => ({
      oid: entry.oid,
      date: new Date(entry.commit.committer.timestamp * 1000).toISOString(),
      author: entry.commit.author.name,
      message: entry.commit.message.split('\n')[0] ?? '',
    }));
  } catch {
    // No commits yet, or the file was never committed.
    return [];
  }
}

/** The content of a file of a project at a commit, or `null`. */
export async function fileAt(root: string, file: string, oid: string): Promise<string | null> {
  const where = await locate(root, file);
  if (where === null || !/^[0-9a-f]{40}$/u.test(oid)) {
    return null;
  }
  try {
    const { blob } = await git.readBlob({ fs, dir: where.dir, oid, filepath: where.filepath });
    return Buffer.from(blob).toString('utf8');
  } catch {
    return null;
  }
}
