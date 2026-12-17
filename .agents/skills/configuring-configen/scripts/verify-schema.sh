#!/usr/bin/env bash
# 一键验证 configen schema / manifest。用法见 --help。
set -uo pipefail

usage() {
  cat <<'EOF'
用法: verify-schema.sh [--no-strict] <schema> <manifest> [cases]

必跑:
  validate --strict <schema>       （--no-strict 时改为 validate <schema>）
  validate <manifest>
  CONFIGEN_MANIFEST=<manifest> doctor <schema>
  dump <schema> --defaults
按条件:
  schema 含 show_when -> test <schema> --cases <cases 或同名 .cases.toml>
  output 已存在        -> check <schema>

环境变量:
  CONFIGEN  指定 configen 二进制；默认先找当前/本脚本仓库的 target/debug/configen，否则 PATH。
EOF
}

strict=1
if [ "${1:-}" = "--no-strict" ]; then
  strict=0
  shift
fi
if [ "${1:-}" = "-h" ] || [ "${1:-}" = "--help" ]; then
  usage
  exit 0
fi
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  usage >&2
  exit 2
fi

schema=$1
manifest=$2
cases=${3:-}

if [ ! -f "$schema" ]; then
  echo "找不到 schema: $schema" >&2
  exit 2
fi
if [ ! -f "$manifest" ]; then
  echo "找不到 manifest: $manifest" >&2
  exit 2
fi

C=${CONFIGEN:-}
if [ -z "$C" ]; then
  root=$(git rev-parse --show-toplevel 2>/dev/null || true)
  script_dir=$(CDPATH='' cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)
  script_root=$(CDPATH='' cd -- "$script_dir/../../../.." 2>/dev/null && pwd -P || true)
  if [ -n "$root" ] && [ -x "$root/target/debug/configen" ]; then
    C="$root/target/debug/configen"
  elif [ -n "$script_root" ] && [ -x "$script_root/target/debug/configen" ]; then
    C="$script_root/target/debug/configen"
  else
    C=configen
  fi
fi
C_orig=$C
if ! C=$(command -v "$C" 2>/dev/null); then
  echo "找不到 configen 可执行文件: $C_orig" >&2
  echo "在仓库根 cargo build，或用 CONFIGEN=/path/to/configen 指定。" >&2
  exit 2
fi

fail=0
step() { printf '\n== %s ==\n' "$1"; }
ok() { printf 'OK: %s\n' "$1"; }
bad() {
  printf 'FAIL: %s\n' "$1"
  fail=1
}
abspath() {
  if command -v realpath >/dev/null 2>&1; then
    realpath "$1"
  else
    (cd "$(dirname "$1")" && printf '%s/%s\n' "$(pwd)" "$(basename "$1")")
  fi
}

step "binary"
printf 'binary: %s\n' "$C"
if version=$("$C" version 2>&1); then
  printf '%s\n' "$version"
  ok "configen version"
else
  printf '%s\n' "$version"
  bad "configen version"
fi

step "schema validate"
if [ "$strict" -eq 1 ]; then
  if out=$("$C" validate --strict "$schema" 2>&1); then
    printf '%s\n' "$out"
    ok "validate --strict"
  else
    printf '%s\n' "$out"
    bad "validate --strict"
  fi
else
  if out=$("$C" validate "$schema" 2>&1); then
    printf '%s\n' "$out"
    ok "validate"
  else
    printf '%s\n' "$out"
    bad "validate"
  fi
fi

step "manifest validate"
if out=$("$C" validate "$manifest" 2>&1); then
  printf '%s\n' "$out"
  ok "manifest validate"
else
  printf '%s\n' "$out"
  bad "manifest validate（既有问题也要报告，不要为绿删改无关条目）"
fi

step "doctor"
if doctor_out=$(CONFIGEN_MANIFEST="$manifest" "$C" doctor "$schema" 2>&1); then
  printf '%s\n' "$doctor_out"
  case "$doctor_out" in
    *"parse: ok"*) ok "doctor parse" ;;
    *) bad "doctor parse" ;;
  esac
  case "$doctor_out" in
    *"lint: 0 error, 0 warning"*) ok "doctor lint" ;;
    *) printf 'WARN: doctor lint 不是 0 error 0 warning，逐行看上面的输出。\n' ;;
  esac
  case "$doctor_out" in
    *"writable: yes"*) ok "doctor writable" ;;
    *) bad "doctor writable" ;;
  esac
  case "$doctor_out" in
    *"actions executable: ok"*) ok "doctor actions executable" ;;
    *) bad "doctor actions executable" ;;
  esac
  manifest_seen=$(printf '%s\n' "$doctor_out" | sed -n 's/^manifest: //p' | head -n 1)
  manifest_seen=${manifest_seen%% (*}
  if [ -n "$manifest_seen" ] && [ "$(abspath "$manifest_seen")" = "$(abspath "$manifest")" ]; then
    ok "doctor manifest 命中传入文件"
  elif [ -n "$manifest_seen" ]; then
    bad "doctor manifest 是 $manifest_seen，不是传入的 $manifest"
  else
    bad "doctor 没有输出 manifest: 行"
  fi
else
  printf '%s\n' "$doctor_out"
  bad "doctor 运行失败"
fi

step "dump --defaults"
if out=$("$C" dump "$schema" --defaults 2>&1); then
  printf '%s\n' "$out"
  ok "dump --defaults"
else
  printf '%s\n' "$out"
  bad "dump --defaults"
fi

if grep -Eq '"show_when"[[:space:]]*:|^[[:space:]]*show_when[[:space:]]*=' "$schema"; then
  step "test (schema 含 show_when)"
  if [ -z "$cases" ]; then
    base=${schema%.*}
    base=${base%.schema}
    if [ -f "${base}.cases.toml" ]; then
      cases="${base}.cases.toml"
    fi
  fi
  if [ -z "$cases" ] || [ ! -f "$cases" ]; then
    base=${schema%.*}
    base=${base%.schema}
    bad "schema 含 show_when，但没有 cases；写 ${base}.cases.toml 或作为第三个参数传入"
  elif out=$("$C" test "$schema" --cases "$cases" 2>&1); then
    printf '%s\n' "$out"
    ok "test $cases"
  else
    printf '%s\n' "$out"
    bad "test $cases"
  fi
else
  printf '\nSKIP: schema 不含 show_when，不跑 test。\n'
fi

output_line=$(printf '%s\n' "${doctor_out:-}" | sed -n 's/^output: //p' | head -n 1)
output_path=${output_line%% (*}
if [ -n "$output_path" ] && [ -f "$output_path" ]; then
  step "check (output 已存在)"
  if out=$("$C" check "$schema" 2>&1); then
    printf '%s\n' "$out"
    ok "check"
  else
    printf '%s\n' "$out"
    bad "check"
  fi
else
  printf '\nSKIP: output 不存在或未配置，不跑 check。\n'
fi

printf '\n== 汇总 ==\n'
printf 'binary:   %s (%s)\n' "$C" "$(printf '%s\n' "${version:-?}" | head -n 1)"
printf 'schema:   %s\nmanifest: %s\n' "$schema" "$manifest"
if [ "$fail" -eq 0 ]; then
  echo "全部通过"
else
  echo "有失败项，见上面的 FAIL。"
fi
exit "$fail"
