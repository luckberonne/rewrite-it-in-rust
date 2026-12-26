// Printed by `cargo riir hooks --for opencode`, for .opencode/plugins/riir.js: it asks `cargo-riir`
// before a file is changed or a command runs, and stops what would loosen the rules of a migration.
import { spawnSync } from "node:child_process";

const WATCHED = new Set(["bash", "edit", "write", "apply_patch"]);

export const Riir = async ({ directory }) => ({
  "tool.execute.before": async ({ tool }, { args }) => {
    if (!WATCHED.has(tool)) return;
    const asked = spawnSync("cargo-riir", ["hooks", "check", "pre-tool-use", "--from", "opencode"], {
      cwd: directory,
      input: JSON.stringify({ cwd: directory, tool_name: tool, tool_input: args }),
      encoding: "utf8",
      timeout: 10000,
    });
    let answer;
    try {
      answer = JSON.parse(asked.stdout);
    } catch {
      return; // Not installed, or nothing to say: the work goes on.
    }
    if (answer.decision === "deny") throw new Error(answer.reason);
  },
});
