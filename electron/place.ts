// Saves an exported page where an AI app asked, without a save window. What an AI app asks for can be steered by text in
// a diagram, so this can only ever write a web page, on this computer, and never over a file that is not an earlier export.
import fs from 'node:fs/promises';
import path from 'node:path';

const MARK = '<meta name="generator" content="Infinigram">';
const code = (err: unknown) => (err as NodeJS.ErrnoException).code;

async function isExport(file: string) {
  const f = await fs.open(file);
  try {
    const { buffer, bytesRead } = await f.read(Buffer.alloc(2000), 0, 2000, 0);
    return buffer.toString('utf8', 0, bytesRead).includes(MARK);
  } finally {
    await f.close();
  }
}

/** Returns the full path of the new file. Without a wanted path, picks a free name in the folder. */
export async function placePage(html: string, name: string, folder: string, wanted = '', replace = false) {
  if (!wanted) {
    for (let i = 1; i < 1000; i++) {
      const to = path.join(folder, `${name}${i > 1 ? ` (${i})` : ''}.html`);
      try {
        await fs.writeFile(to, html, { flag: 'wx' });
        return to;
      } catch (err) {
        if (code(err) !== 'EEXIST') throw err;
      }
    }
    throw new Error(`There are too many files called ${name} in ${folder}.`);
  }
  if (/^[\\/]{2}/.test(wanted)) throw new Error('The file has to be on this computer, not on a network path.');
  if (!path.isAbsolute(wanted)) throw new Error('Give the full path of the file, starting from the drive or root.');
  const to = path.normalize(wanted);
  if (!/\.html?$/i.test(to)) throw new Error('The file name has to end in .html.');
  try {
    await fs.writeFile(to, html, { flag: 'wx' });
    return to;
  } catch (err) {
    if (code(err) === 'ENOENT') throw new Error(`There is no folder ${path.dirname(to)}.`);
    if (code(err) !== 'EEXIST') throw new Error(`${to} could not be written (${code(err)}).`);
  }
  if (!(await isExport(to).catch(() => false)))
    throw new Error(`${to} already exists and is not an Infinigram export, so it was left alone. Choose another name.`);
  if (!replace) throw new Error(`${to} already exists. Set replace to true to export over it, or choose another name.`);
  const tmp = to + '.saving';
  await fs.writeFile(tmp, html);
  await fs.rename(tmp, to);
  return to;
}
