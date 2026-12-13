#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TS_DIR="${REPO_ROOT}/editor/tree-sitter-think"
HELIX_CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/helix"
HELIX_RUNTIME_DIR="${HELIX_CONFIG_DIR}/runtime"
NIX_RT_DIR="${NIX_HELIX_RUNTIME:-${HELIX_CONFIG_DIR}/nix-runtime}"
LANG_TOML="${HELIX_CONFIG_DIR}/languages.toml"

install_into_runtime() {
  local rt_dir="$1"

  # If `rt_dir` (or its grammars/queries subdir) is a read-only symlink into /nix/store,
  # materialize a writable overlay directory of symlinks so all existing Nix grammars/themes
  # keep working alongside custom grammars like `think`.
  if [ -L "${rt_dir}" ]; then
    local target
    target="$(readlink -f "${rt_dir}")"
    if [[ "${target}" == /nix/store/* ]]; then
      echo "==> Materializing writable symlink overlay for ${rt_dir} (from ${target})..."
      rm "${rt_dir}"
      mkdir -p "${rt_dir}/grammars" "${rt_dir}/queries"
      for entry in "${target}"/*; do
        [ -e "${entry}" ] || continue
        local base
        base="$(basename "${entry}")"
        if [ "${base}" != "grammars" ] && [ "${base}" != "queries" ]; then
          ln -sfn "${entry}" "${rt_dir}/${base}"
        fi
      done
      if [ -d "${target}/grammars" ]; then
        for g in "${target}/grammars/"*; do
          [ -e "${g}" ] && ln -sfn "${g}" "${rt_dir}/grammars/$(basename "${g}")"
        done
      fi
      if [ -d "${target}/queries" ]; then
        for q in "${target}/queries/"*; do
          [ -e "${q}" ] && ln -sfn "${q}" "${rt_dir}/queries/$(basename "${q}")"
        done
      fi
    fi
  fi

  for sub in grammars queries; do
    if [ -L "${rt_dir}/${sub}" ]; then
      local sub_target
      sub_target="$(readlink -f "${rt_dir}/${sub}")"
      if [[ "${sub_target}" == /nix/store/* ]]; then
        rm "${rt_dir}/${sub}"
        mkdir -p "${rt_dir}/${sub}"
        for item in "${sub_target}/"*; do
          [ -e "${item}" ] && ln -sfn "${item}" "${rt_dir}/${sub}/$(basename "${item}")"
        done
      fi
    fi
  done

  mkdir -p "${rt_dir}/grammars" "${rt_dir}/queries/think"
  rm -f "${rt_dir}/grammars/think.so"
  cp "${TS_DIR}/queries/"*.scm "${rt_dir}/queries/think/"
  cc -O2 -fPIC -shared \
    -I "${TS_DIR}/src" \
    "${TS_DIR}/src/parser.c" \
    -o "${rt_dir}/grammars/think.so"
}

echo "==> Regenerating Tree-sitter C parser..."
python3 "${TS_DIR}/generate_parser.py"

echo "==> Installing into ${HELIX_RUNTIME_DIR}..."
install_into_runtime "${HELIX_RUNTIME_DIR}"

if [ -n "${NIX_HELIX_RUNTIME:-}" ] || [ -e "${NIX_RT_DIR}" ] || [ -L "${NIX_RT_DIR}" ]; then
  if [ "${NIX_RT_DIR}" != "${HELIX_RUNTIME_DIR}" ]; then
    echo "==> Installing into Nix Helix runtime (${NIX_RT_DIR})..."
    install_into_runtime "${NIX_RT_DIR}"
  fi
fi

if [ ! -f "${LANG_TOML}" ] || ! grep -q 'name = "think"' "${LANG_TOML}"; then
  echo "==> Registering Think language in ${LANG_TOML}..."
  if [ -f "${LANG_TOML}" ] && [ -s "${LANG_TOML}" ]; then
    printf "\n" >> "${LANG_TOML}"
  fi
  cat >> "${LANG_TOML}" <<EOF
[language-server.think-lsp]
command = "${REPO_ROOT}/think"
args = ["--lsp"]

[[language]]
name = "think"
scope = "source.think"
injection-regex = "^(think|th)$"
file-types = ["th"]
shebangs = ["think"]
comment-token = "#"
roots = ["Package.swift"]
language-servers = ["think-lsp"]
indent = { tab-width = 2, unit = "  " }
grammar = "think"

[[grammar]]
name = "think"
source = { path = "${TS_DIR}" }
EOF
else
  echo "==> ${LANG_TOML} already contains a 'think' entry; leaving it untouched."
fi

if command -v hx >/dev/null 2>&1; then
  echo "==> Verifying hx --health think:"
  hx --health think
fi

if command -v thx >/dev/null 2>&1; then
  echo "==> Verifying thx --health think:"
  thx --health think
fi
