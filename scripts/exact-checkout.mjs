import { existsSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

export const defaultPath = '../exact';
export const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const linked = resolve(root, '.exact/checkout');
export const checkout =
  process.env.EXACT ?? process.env.EXACT2
    ? resolve(root, process.env.EXACT ?? process.env.EXACT2)
    : existsSync(linked)
      ? linked
      : resolve(root, defaultPath);
