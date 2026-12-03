#!/bin/sh
# Clang that targets x86_64-pc-windows-msvc unless the arguments already
# name a target or only ask for the version or resource directory.
for a in "$@"; do
  case "$a" in
    --target*|-target|--version|-print-resource-dir) exec /usr/lib/llvm-21/bin/clang "$@" ;;
  esac
done
exec /usr/lib/llvm-21/bin/clang --target=x86_64-pc-windows-msvc "$@"
