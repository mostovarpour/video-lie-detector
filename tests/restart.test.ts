import { strict as assert } from "node:assert";
import { spawnSync } from "node:child_process";
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

// Exercise the macOS script in a disposable checkout. The real service, network,
// Homebrew and user profile must never be touched, including on a failing test.
function restart(scenario: string) {
  const root = mkdtempSync(join(tmpdir(), "verity-restart-"));
  try {
    const scripts = join(root, "scripts");
    mkdirSync(scripts);
    mkdirSync(join(root, "Library/LaunchAgents"), { recursive: true });
    writeFileSync(join(root, "Library/LaunchAgents/dev.verity.video.plist"), "");
    copyFileSync("scripts/tailscale.sh", join(scripts, "tailscale.sh"));
    writeFileSync(
      join(scripts, "env.sh"),
      `
uname() { echo Darwin; }
plutil() { echo "$PWD"; }
tailscale() { echo "test"; }
jq() { cat >/dev/null; echo owner; }
sleep() { :; }
curl() {
  if [ "$1" = "--max-time" ]; then
    case "$SCENARIO" in
      hung) return 7 ;;
      timedout) return 28 ;;
      *) return 0 ;;
    esac
  fi
  test -f replacement
}
launchctl() {
  case "$1" in
    print)
      if [ -f replacement ]; then echo 'pid = 2'; else echo 'pid = 1'; fi ;;
    kill)
      echo "$@" >> commands
      if [ "$SCENARIO" = normal ]; then touch replacement; fi ;;
    kickstart)
      echo "$@" >> commands
      touch replacement ;;
    *) return 1 ;;
  esac
}
`,
    );
    const result = spawnSync("/bin/sh", ["scripts/tailscale.sh", "restart"], {
      cwd: root,
      env: { HOME: root, PATH: "/usr/bin:/bin", SCENARIO: scenario },
      encoding: "utf8",
      timeout: 6000,
    });
    assert.ifError(result.error);
    const calls = readFileSync(join(root, "commands"), "utf8").trim().split("\n");
    assert.match(calls[0]!, /^kill SIGTERM gui\/\d+\/dev\.verity\.video$/);
    return { code: result.status, calls };
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
}

test("the restart helper replaces only an unresponsive Verity process with a closed listener", () => {
  const normal = restart("normal");
  assert.equal(normal.code, 0);
  assert.equal(normal.calls.length, 1);
  const hung = restart("hung");
  assert.equal(hung.code, 0);
  assert.equal(hung.calls.length, 2);
  assert.match(hung.calls[1]!, /^kickstart -k gui\/\d+\/dev\.verity\.video$/);
  for (const scenario of ["healthy", "timedout"]) {
    const unchanged = restart(scenario);
    assert.equal(unchanged.code, 1);
    assert.equal(unchanged.calls.length, 1);
  }
});
