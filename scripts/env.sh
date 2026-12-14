# Source from the repository root. Prefer project-local tools when present.
if [ -d "$PWD/.runtime/rustup" ]; then
  export RUSTUP_HOME="$PWD/.runtime/rustup"
  export CARGO_HOME="$PWD/.runtime/cargo"
  export PATH="$CARGO_HOME/bin:$PATH"
fi
if [ -d /opt/homebrew/opt/node@24/bin ]; then
  export PATH="/opt/homebrew/opt/node@24/bin:$PATH"
fi
export PATH="$PWD/.runtime/tools:$PATH:/opt/homebrew/bin:/usr/local/bin"
