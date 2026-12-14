#!/bin/sh
# Manage only Verity's macOS service and its private HTTPS listener.
set -eu
umask 077
cd "$(dirname "$0")/.."
. ./scripts/env.sh

label=dev.verity.video
domain="gui/$(id -u)"
service="$domain/$label"
plist="$HOME/Library/LaunchAgents/$label.plist"
target=http://127.0.0.1:4317
die() { echo "$*" >&2; exit 1; }

[ "$(uname)" = Darwin ] || die "This helper is for macOS. See README.md for manual Serve setup."
command -v tailscale >/dev/null || die "Install the Tailscale CLI and sign in first."
command -v jq >/dev/null || die "Install jq first."

node_status=$(tailscale status --json)
host=$(printf '%s' "$node_status" | jq -er 'select(.BackendState=="Running")|.Self.DNSName|rtrimstr(".")|select(endswith(".ts.net"))') || die "Tailscale must be signed in."
owner=$(printf '%s' "$node_status" | jq -er '.User[(.Self.UserID|tostring)].LoginName |select(type=="string" and length>0)') || die "A user-owned Tailscale device is required."

# Include foreground routes in the collision check. A different website, TCP
# listener or Funnel must never be replaced, even on a shared development Mac.
route_state() {
  tailscale serve status --json | jq -er --arg key "$host:443" --arg target "$target" '
    if (any(.Foreground[]?; .TCP["443"] != null)) or .AllowFunnel[$key] == true then "busy"
    elif .TCP["443"] == null and .Web[$key] == null then "free"
    elif .Web[$key].Handlers == {"/":{"Proxy":$target}} and .TCP["443"].HTTPS == true then "verity"
    else "busy" end'
}

check_owner() {
  [ -f "$plist" ] && [ "$(plutil -extract WorkingDirectory raw "$plist")" = "$PWD" ] ||
    die "The launch agent does not belong to this workspace."
}

service_pid() {
  launchctl print "$service" 2>/dev/null | awk '$1 == "pid" && $2 == "=" { print $3; exit }'
}

wait_for_server() {
  curl --retry 12 --retry-delay 1 --retry-connrefused --fail -sS "$target/api/status" >/dev/null
}

wait_for_replacement() {
  remaining=$1
  while [ "$remaining" -gt 0 ]; do
    current=$(service_pid)
    if [ -n "$current" ] && [ "$current" != "$previous" ]; then
      return 0
    fi
    remaining=$((remaining - 1))
    sleep 1
  done
  return 1
}

case "${1:-}" in
  up)
    [ -x target/release/verity ] && [ -f dist/index.html ] || die "Run ./scripts/setup.sh first."
    route=$(route_state)
    [ "$route" != busy ] || die "Port 443 is already in use. Existing routes were left unchanged."
    if [ -f "$plist" ]; then
      check_owner
    else
      if launchctl print "$service" >/dev/null 2>&1 || lsof -nP -iTCP:4317 -sTCP:LISTEN >/dev/null 2>&1; then
        die "Stop the existing server on 4317 before installing the service."
      fi
      mkdir -p .runtime "$HOME/Library/LaunchAgents"
      jq -n --arg root "$PWD" --arg label "$label" --arg host "$host" --arg owner "$owner" '
        {
          Label:$label, WorkingDirectory:$root,
          ProgramArguments:[($root+"/target/release/verity")],
          EnvironmentVariables:{
            PATH:($root+"/.runtime/tools:/opt/homebrew/opt/node@24/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin"),
            VERITY_TAILSCALE_HOST:$host, VERITY_TAILSCALE_OWNER:$owner
          },
          KeepAlive:true, RunAtLoad:true, ThrottleInterval:10,
          StandardErrorPath:($root+"/.runtime/verity.log")
        }' | plutil -convert xml1 -o "$plist" -
    fi
    if ! launchctl print "$service" >/dev/null 2>&1; then
      launchctl bootstrap "$domain" "$plist"
    fi
    wait_for_server
    if [ "$route" = free ]; then
      tailscale serve --bg --https=443 "$target"
    fi
    [ "$(route_state)" = verity ] || die "Could not verify private Serve configuration."
    echo "Open https://$host/ on a device signed in to your Tailscale account."
    ;;
  restart)
    check_owner
    previous=$(service_pid)
    [ -n "$previous" ] || die "Verity is not running. Check status before restarting."
    launchctl kill SIGTERM "$service"
    # Wait for the replacement process so a successful request cannot come
    # from the old server during graceful shutdown.
    if ! wait_for_replacement 20; then
      # A paused media stream can keep graceful shutdown waiting even after
      # the listener has closed. Only finish stopping the old service when
      # it has actually stopped accepting connections.
      probe=0
      curl --max-time 2 -s "$target/api/status" >/dev/null || probe=$?
      if [ "$probe" -eq 7 ] && [ "$(service_pid)" = "$previous" ]; then
        launchctl kickstart -k "$service"
      fi
      wait_for_replacement 15 || die "Waiting for the old server to finish. Check status for details."
    fi
    wait_for_server
    echo "Verity is listening on $target."
    ;;
  status)
    tailscale serve status
    launchctl print "$service" | grep 'state =\|pid =' || true
    curl -fsS "$target/api/status"
    echo
    ;;
  down)
    check_owner
    if [ "$(route_state)" = verity ]; then
      tailscale serve --https=443 off
    fi
    if launchctl print "$service" >/dev/null 2>&1; then
      launchctl bootout "$service"
    fi
    mv "$plist" ".runtime/$label.disabled.plist"
    ;;
  *) die "Use scripts/tailscale.sh up, status, restart or down." ;;
esac
