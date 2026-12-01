# shellcheck shell=bash
# Read KEY=VALUE lines from a .env file without executing it. Source this file.

# Path of the main clone's .env, from any worktree; $1 is a directory inside the repo.
dotenv_main_file() {
  local common
  common="$(git -C "$1" rev-parse --path-format=absolute --git-common-dir)"
  printf '%s/.env' "$(dirname "$common")"
}

# dotenv_value FILE NAME: prints the last value of NAME (quotes stripped), or nothing.
dotenv_value() {
  local file="$1" name="$2" line val=""
  while IFS= read -r line || [[ -n "$line" ]]; do
    [[ "$line" =~ ^[[:space:]]*# ]] && continue
    if [[ "$line" =~ ^[[:space:]]*${name}=(.*)$ ]]; then
      val="${BASH_REMATCH[1]}"
      val="${val%$'\r'}"
      if [[ "$val" =~ ^\"(.*)\"$ || "$val" =~ ^\'(.*)\'$ ]]; then val="${BASH_REMATCH[1]}"; fi
    fi
  done < "$file"
  printf '%s' "$val"
}

# dotenv_export FILE NAME...: exports each NAME that is empty in the environment
# and set in FILE. A missing FILE is not an error.
dotenv_export() {
  local file="$1" name val
  shift
  [[ -f "$file" ]] || return 0
  for name in "$@"; do
    [[ -n "${!name:-}" ]] && continue
    val="$(dotenv_value "$file" "$name")"
    [[ -n "$val" ]] && export "$name=$val"
  done
  return 0
}
