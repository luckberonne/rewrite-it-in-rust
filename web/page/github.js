// The files of a public GitHub repository, from the browser: one call for the list (60 an hour
// without an account), and the files from raw.githubusercontent.com, which has no such limit.
export async function download(repo, onProgress = () => {}) {
  const answer = await fetch(`https://api.github.com/repos/${repo}/git/trees/HEAD?recursive=1`);
  if (!answer.ok) throw new Error(`GitHub answered ${answer.status} for ${repo}`);
  const { sha, tree, truncated } = await answer.json();
  if (truncated) throw new Error(`${repo} is too big to list`);
  // No links or submodules: `scan` does not follow them.
  const wanted = tree.filter((f) => f.type === "blob" && f.mode !== "120000");
  const files = [];
  let next = 0;
  const work = async () => {
    while (next < wanted.length) {
      const { path } = wanted[next++];
      const url = path.split("/").map(encodeURIComponent).join("/");
      const file = await fetch(`https://raw.githubusercontent.com/${repo}/${sha}/${url}`);
      if (!file.ok) throw new Error(`GitHub answered ${file.status} for ${path}`);
      files.push([path, new Uint8Array(await file.arrayBuffer())]);
      onProgress(files.length, wanted.length);
    }
  };
  await Promise.all(Array.from({ length: 16 }, work));
  // The order of the downloads must not show in the report.
  files.sort(([a], [b]) => (a < b ? -1 : 1));
  return { sha, files };
}
