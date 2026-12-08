#!/usr/bin/env node
/**
 * GitHub triage loop for Apechi/XiaomayEarbudsWin.
 *
 * Polls open pull requests and issues, then runs `omp -p` once per new or
 * updated item:
 *   - PRs first: read-only review in a detached worktree at the PR head.
 *   - Issues next: an attempted fix on branch `fix/issue-<n>` in its own
 *     worktree, committed locally. Never pushed, never merged.
 *
 * State and logs live in .github-triage/ (gitignored). Worktrees are kept so
 * you can inspect the result; delete .github-triage/worktrees to start fresh.
 *
 * Requirements: Node 18+, git, omp on PATH. Set GH_TOKEN (or GITHUB_TOKEN) to
 * raise the GitHub API rate limit; it is never printed or stored.
 *
 * Usage:
 *   node tools/github-loop.mjs --once
 *   node tools/github-loop.mjs --watch 600
 *   node tools/github-loop.mjs --once --dry-run
 *   node tools/github-loop.mjs --once --pr-only --limit 1
 */

import { spawn, execFileSync } from "node:child_process";
import {
  createWriteStream,
  existsSync,
  mkdirSync,
  readFileSync,
  renameSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const TRIAGE_DIR = path.join(ROOT, ".github-triage");
const WORKTREES_DIR = path.join(TRIAGE_DIR, "worktrees");
const LOGS_DIR = path.join(TRIAGE_DIR, "logs");
const STATE_PATH = path.join(TRIAGE_DIR, "state.json");
const PROMPTS_DIR = path.join(ROOT, "tools", "github-prompts");
const OMP = process.env.OMP_BIN || "omp";

const argv = process.argv.slice(2);
const opts = {
  watch: false,
  interval: 300,
  dryRun: false,
  force: false,
  prOnly: false,
  issuesOnly: false,
  limit: 0,
  model: "",
  thinking: "",
  itemTimeoutMin: 60,
  repo: "",
  verbose: false,
  help: false,
};

function usage(exitCode = 0) {
  const text = `Usage: node tools/github-loop.mjs [options]

Polls open PRs and issues for the origin repo and runs omp on new/updated
items. PRs are reviewed first (read-only); issues are fixed on a local branch.

Options:
  --once                  Run a single pass (default).
  --watch [seconds]       Keep looping; interval defaults to 300s.
  --interval <seconds>    Interval used by --watch (default 300).
  --dry-run               Show what would run; touch nothing.
  --force                 Re-process items even if updated_at is unchanged.
  --pr-only               Only review pull requests.
  --issues-only           Only attempt issue fixes.
  --limit <n>             Process at most n items this pass.
  --repo <owner/name>     Override the repo inferred from origin.
  --model <name>          Pass --model to omp children.
  --thinking <level>      Pass --thinking to omp children.
  --item-timeout <min>    Kill an item's omp run after n minutes (0 = off).
  --verbose               Tee child output to this terminal as well.
  --help                  Show this help.

Environment:
  GH_TOKEN / GITHUB_TOKEN  Optional GitHub token (raises API rate limit).
  .github-triage/gh_token  Fallback token file, read if the env vars are unset.
  OMP_BIN                  Alternative omp executable.

Artifacts:
  .github-triage/state.json          processed item -> updated_at
  .github-triage/logs/*.md           one log per omp run
  .github-triage/worktrees/<id>      persistent worktree per item
`;
  console.log(text);
  process.exit(exitCode);
}

function die(message) {
  console.error(`github-loop: ${message}`);
  process.exit(2);
}

for (let i = 0; i < argv.length; i++) {
  const raw = argv[i];
  if (!raw.startsWith("--")) die(`unexpected argument: ${raw}`);
  const eq = raw.indexOf("=");
  const flag = eq === -1 ? raw : raw.slice(0, eq);
  const inline = eq === -1 ? undefined : raw.slice(eq + 1);
  const takeValue = (name) => {
    if (inline !== undefined) return inline;
    const next = argv[i + 1];
    if (next === undefined || next.startsWith("--")) {
      die(`${name} needs a value`);
    }
    i++;
    return next;
  };
  const takeNumber = (name) => {
    const value = Number(takeValue(name));
    if (!Number.isFinite(value) || value < 0) die(`${name} must be a number`);
    return value;
  };

  switch (flag) {
    case "--once":
      opts.watch = false;
      break;
    case "--watch":
      opts.watch = true;
      if (inline !== undefined) {
        opts.interval = takeNumber("--watch");
      } else if (argv[i + 1] !== undefined && !argv[i + 1].startsWith("--")) {
        opts.interval = takeNumber("--watch");
      }
      break;
    case "--interval":
      opts.interval = takeNumber("--interval");
      break;
    case "--dry-run":
      opts.dryRun = true;
      break;
    case "--force":
      opts.force = true;
      break;
    case "--pr-only":
      opts.prOnly = true;
      break;
    case "--issues-only":
      opts.issuesOnly = true;
      break;
    case "--limit":
      opts.limit = Math.floor(takeNumber("--limit"));
      break;
    case "--repo":
      opts.repo = takeValue("--repo");
      break;
    case "--model":
      opts.model = takeValue("--model");
      break;
    case "--thinking":
      opts.thinking = takeValue("--thinking");
      break;
    case "--item-timeout":
      opts.itemTimeoutMin = takeNumber("--item-timeout");
      break;
    case "--verbose":
      opts.verbose = true;
      break;
    case "--help":
      opts.help = true;
      break;
    default:
      die(`unknown option: ${flag}`);
  }
}

if (opts.help) usage(0);
if (opts.prOnly && opts.issuesOnly) die("--pr-only and --issues-only conflict");
if (opts.watch && opts.interval < 30) {
  die("--interval must be at least 30 seconds");
}

/* ------------------------------- git -------------------------------- */

function git(args, cwd = ROOT) {
  try {
    return execFileSync("git", args, {
      cwd,
      encoding: "utf8",
      stdio: ["ignore", "pipe", "pipe"],
      windowsHide: true,
    }).trim();
  } catch (error) {
    const detail = String(error.stderr || error.message).trim();
    throw new Error(`git ${args.join(" ")} failed: ${detail}`);
  }
}

function inferRepo() {
  if (opts.repo) return opts.repo;
  const remote = git(["remote", "get-url", "origin"]);
  const match = remote.match(/github\.com[:/]([^/]+\/[^/]+?)(?:\.git)?$/i);
  if (!match) die(`cannot parse GitHub repo from origin: ${remote}`);
  return match[1];
}

const REPO = inferRepo();

/* ------------------------------- GitHub ------------------------------ */

const token =
  process.env.GH_TOKEN || process.env.GITHUB_TOKEN || readTokenFile();

function readTokenFile() {
  try {
    return readFileSync(path.join(TRIAGE_DIR, "gh_token"), "utf8").trim();
  } catch {
    return "";
  }
}
const headers = {
  Accept: "application/vnd.github+json",
  "User-Agent": "xiaomay-github-loop",
  "X-GitHub-Api-Version": "2022-11-28",
};
if (token) headers.Authorization = `Bearer ${token}`;

async function gh(pathname) {
  const url = pathname.startsWith("http")
    ? pathname
    : `https://api.github.com/repos/${REPO}${pathname}`;
  const response = await fetch(url, { headers });
  if (!response.ok) {
    const body = (await response.text()).slice(0, 300);
    throw new Error(`GitHub ${response.status} for ${url}: ${body}`);
  }
  const data = await response.json();
  const link = response.headers.get("link") || "";
  const next = link.match(/<([^>]+)>;\s*rel="next"/)?.[1];
  return { data, next };
}

async function ghAll(pathname) {
  const out = [];
  let next = pathname;
  while (next) {
    const page = await gh(next);
    out.push(...page.data);
    next = page.next;
  }
  return out;
}

async function loadItems() {
  const [rawIssues, pulls] = await Promise.all([
    ghAll("/issues?state=open&per_page=100&sort=updated&direction=asc"),
    ghAll("/pulls?state=open&per_page=100&sort=updated&direction=asc"),
  ]);

  const prs = pulls.map((pr) => ({
    type: "pr",
    number: pr.number,
    title: pr.title,
    url: pr.html_url,
    updatedAt: pr.updated_at,
    createdAt: pr.created_at,
    author: pr.user?.login || "unknown",
    body: pr.body || "",
    baseSha: pr.base?.sha || "",
    headSha: pr.head?.sha || "",
    changedFiles: pr.changed_files || 0,
    additions: pr.additions || 0,
    deletions: pr.deletions || 0,
  }));

  const issues = rawIssues
    .filter((issue) => !issue.pull_request)
    .map((issue) => ({
      type: "issue",
      number: issue.number,
      title: issue.title,
      url: issue.html_url,
      updatedAt: issue.updated_at,
      createdAt: issue.created_at,
      author: issue.user?.login || "unknown",
      body: issue.body || "",
    }));

  // PRs first: the user wants pull requests checked before issue work.
  const byCreated = (a, b) => Date.parse(a.createdAt) - Date.parse(b.createdAt);
  return [...prs.sort(byCreated), ...issues.sort(byCreated)];
}

/* ------------------------------- state ------------------------------- */

function loadState() {
  try {
    const parsed = JSON.parse(readFileSync(STATE_PATH, "utf8"));
    if (parsed && typeof parsed.seen === "object") return parsed;
  } catch {
    /* first run */
  }
  return { repo: REPO, seen: {} };
}

function saveState(state) {
  mkdirSync(TRIAGE_DIR, { recursive: true });
  const tmp = `${STATE_PATH}.tmp`;
  writeFileSync(tmp, `${JSON.stringify(state, null, 2)}\n`);
  renameSync(tmp, STATE_PATH);
}

const itemKey = (item) => `${item.type}:${item.number}`;

/* ----------------------------- worktrees ----------------------------- */

function linkSharedDir(target, link) {
  if (!existsSync(target) || existsSync(link)) return;
  try {
    symlinkSync(target, link, "junction");
  } catch {
    /* optional speed-up only */
  }
}

function prepareWorktree(item) {
  mkdirSync(WORKTREES_DIR, { recursive: true });
  git(["worktree", "prune"]);
  const worktree = path.join(WORKTREES_DIR, `${item.type}-${item.number}`);

  if (item.type === "pr") {
    const ref = `refs/triage/pr-${item.number}`;
    git(["fetch", "-q", "origin", `+pull/${item.number}/head:${ref}`]);
    if (existsSync(path.join(worktree, ".git"))) {
      git(["-C", worktree, "checkout", "-q", "--detach", ref]);
    } else {
      git(["worktree", "add", "-q", "--detach", worktree, ref]);
    }
    linkSharedDir(path.join(ROOT, "node_modules"), path.join(worktree, "node_modules"));
    linkSharedDir(
      path.join(ROOT, "src-tauri", "target"),
      path.join(worktree, "src-tauri", "target"),
    );
    return { worktree, branch: `detached@${item.headSha.slice(0, 7)}` };
  }

  const branch = `fix/issue-${item.number}`;
  git(["fetch", "-q", "origin", "main"]);
  if (existsSync(path.join(worktree, ".git"))) {
    git(["-C", worktree, "checkout", "-q", branch]);
  } else {
    const exists = git([
      "branch",
      "--list",
      "--format=%(refname:short)",
      branch,
    ]);
    if (exists) {
      git(["worktree", "add", "-q", worktree, branch]);
    } else {
      git(["worktree", "add", "-q", "-b", branch, worktree, "origin/main"]);
    }
  }
  linkSharedDir(path.join(ROOT, "node_modules"), path.join(worktree, "node_modules"));
  linkSharedDir(
    path.join(ROOT, "src-tauri", "target"),
    path.join(worktree, "src-tauri", "target"),
  );
  return { worktree, branch };
}

/* ------------------------------ prompts ------------------------------ */

function clip(text, limit = 12000) {
  const value = String(text ?? "");
  if (value.length <= limit) return value;
  return `${value.slice(0, limit)}\n\n…[truncated; read the full text at the item URL]`;
}

function neutralizeUntrusted(text) {
  return clip(text).replace(/<\/untrusted/gi, "<\\/untrusted");
}

function render(template, vars) {
  return template.replace(/\{\{(\w+)\}\}/g, (match, key) =>
    Object.hasOwn(vars, key) ? String(vars[key]) : match,
  );
}

/* -------------------------------- run -------------------------------- */

function readPrompt(name) {
  return readFileSync(path.join(PROMPTS_DIR, name), "utf8");
}

function toolSetFor(item) {
  // PR review is intentionally read-only at the tool level; bash can still
  // touch the worktree, so the prompt also forbids writes.
  return item.type === "pr"
    ? "read,bash,grep,glob,web_search"
    : "read,bash,edit,write,grep,glob,todo";
}

function buildPrompt(item, prep) {
  const template = readPrompt(item.type === "pr" ? "pr-review.md" : "issue-fix.md");
  return render(template, {
    repo: REPO,
    type: item.type,
    number: item.number,
    title: item.title,
    url: item.url,
    author: item.author,
    body: neutralizeUntrusted(item.body),
    baseSha: item.baseSha,
    headSha: item.headSha,
    changedFiles: item.changedFiles,
    additions: item.additions,
    deletions: item.deletions,
    worktree: prep.worktree,
    branch: prep.branch,
    root: ROOT,
  });
}

function spawnOmp(item, worktree, prompt, logStream) {
  const args = ["-p", "--mode", "text", "--cwd", worktree, "--tools", toolSetFor(item)];
  if (opts.model) args.push("--model", opts.model);
  if (opts.thinking) args.push("--thinking", opts.thinking);
  args.push(prompt);

  const child = spawn(OMP, args, {
    cwd: ROOT,
    windowsHide: true,
    stdio: ["ignore", "pipe", "pipe"],
  });

  child.stdout.on("data", (chunk) => {
    logStream.write(chunk);
    if (opts.verbose) process.stdout.write(chunk);
  });
  child.stderr.on("data", (chunk) => {
    logStream.write(chunk);
    if (opts.verbose) process.stderr.write(chunk);
  });

  let timedOut = false;
  const timer =
    opts.itemTimeoutMin > 0
      ? setTimeout(() => {
          timedOut = true;
          child.kill("SIGTERM");
        }, opts.itemTimeoutMin * 60_000)
      : null;

  return new Promise((resolve) => {
    child.on("error", (error) => {
      clearTimeout(timer);
      resolve({ ok: false, timedOut, error: error.message });
    });
    child.on("close", (code) => {
      clearTimeout(timer);
      resolve({ ok: code === 0 && !timedOut, timedOut, code });
    });
  });
}

async function runItem(item) {
  const prep = opts.dryRun
    ? {
        worktree: path.join(WORKTREES_DIR, `${item.type}-${item.number}`),
        branch:
          item.type === "pr"
            ? `detached@${item.headSha.slice(0, 7)}`
            : `fix/issue-${item.number}`,
      }
    : prepareWorktree(item);
  const prompt = buildPrompt(item, prep);
  const stamp = new Date().toISOString().replace(/[:.]/g, "-");
  const logPath = path.join(LOGS_DIR, `${item.type}-${item.number}-${stamp}.md`);

  if (opts.dryRun) {
    console.log(
      `  would run: ${OMP} -p --cwd ${prep.worktree} --tools ${toolSetFor(item)}` +
        `${opts.model ? ` --model ${opts.model}` : ""}` +
        ` <prompt ${prompt.length} chars>`,
    );
    console.log(`  would log: ${logPath}`);
    return true;
  }

  mkdirSync(LOGS_DIR, { recursive: true });
  const logStream = createWriteStream(logPath);
  logStream.write(
    `# ${item.type.toUpperCase()} #${item.number}: ${item.title}\n\n` +
      `- URL: ${item.url}\n` +
      `- Worktree: ${prep.worktree}\n` +
      `- Branch: ${prep.branch}\n` +
      `- Started: ${new Date().toISOString()}\n\n---\n\n`,
  );

  console.log(`  worktree: ${prep.worktree}`);
  console.log(`  log: ${logPath}`);
  const result = await spawnOmp(item, prep.worktree, prompt, logStream);

  logStream.write(
    `\n\n---\n\nFinished: ${new Date().toISOString()}\n` +
      `Result: ${result.ok ? "ok" : result.timedOut ? "timed out" : `failed (${result.error || result.code})`}\n`,
  );
  await new Promise((resolve) => logStream.end(resolve));

  if (result.ok) {
    console.log("  ✓ done");
  } else if (result.timedOut) {
    console.error(`  ✗ timed out after ${opts.itemTimeoutMin} min`);
  } else {
    console.error(`  ✗ failed${result.error ? `: ${result.error}` : ` (exit ${result.code})`}`);
  }
  return result.ok;
}

/* ------------------------------- cycle ------------------------------- */

async function cycle(state) {
  console.log(`[github-loop] ${REPO} @ ${new Date().toISOString()}`);
  const items = await loadItems();
  let pending = items.filter((item) => {
    if (opts.prOnly && item.type !== "pr") return false;
    if (opts.issuesOnly && item.type !== "issue") return false;
    if (opts.force) return true;
    return state.seen[itemKey(item)] !== item.updatedAt;
  });

  if (opts.limit > 0) pending = pending.slice(0, opts.limit);

  console.log(
    `  ${items.filter((i) => i.type === "pr").length} open PR(s), ` +
      `${items.filter((i) => i.type === "issue").length} open issue(s); ` +
      `${pending.length} to process`,
  );
  if (pending.length === 0) {
    console.log("  nothing new");
    return 0;
  }

  let failures = 0;
  for (const item of pending) {
    console.log(`→ ${item.type} #${item.number}: ${item.title}`);
    try {
      const ok = await runItem(item);
      if (ok) {
        if (!opts.dryRun) {
          state.seen[itemKey(item)] = item.updatedAt;
          saveState(state);
        }
      } else {
        failures++;
      }
    } catch (error) {
      failures++;
      console.error(`  ✗ ${error.message}`);
    }
  }
  return failures;
}

/* ------------------------------- main -------------------------------- */

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function main() {
  if (!existsSync(path.join(ROOT, ".git"))) {
    die(`not a git checkout: ${ROOT}`);
  }
  if (!opts.dryRun) {
    try {
      execFileSync(OMP, ["--version"], { stdio: "ignore", windowsHide: true });
    } catch {
      die(`omp not found (set OMP_BIN); tried: ${OMP}`);
    }
  }

  const state = loadState();
  state.repo = REPO;

  if (!opts.watch) {
    const failures = await cycle(state);
    process.exitCode = failures > 0 ? 1 : 0;
    return;
  }

  process.on("SIGINT", () => {
    console.log("\n[github-loop] stopped");
    process.exit(130);
  });

  for (;;) {
    let failures = 0;
    try {
      failures = await cycle(state);
    } catch (error) {
      failures = 1;
      console.error(`[github-loop] cycle failed: ${error.message}`);
    }
    console.log(
      `[github-loop] sleeping ${opts.interval}s` +
        (failures ? ` (${failures} item(s) failed, will retry)` : ""),
    );
    await sleep(opts.interval * 1000);
  }
}

main().catch((error) => {
  console.error(`[github-loop] fatal: ${error.stack || error.message}`);
  process.exit(2);
});
