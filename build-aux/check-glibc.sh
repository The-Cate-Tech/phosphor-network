#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Fail if a binary strictly needs a newer glibc than the given version.
# (Weak symbols are optional: Rust checks for them at run time.)
#   check-glibc.sh BINARY 2.39
set -eu
newest=$(objdump -T "$1" | grep 'UND' | grep -v ' w ' | grep -o 'GLIBC_[0-9.]*' | sed 's/GLIBC_//' | sort -Vu | tail -1)
echo "$1 needs glibc $newest (limit $2)"
[ "$(printf '%s\n%s\n' "$newest" "$2" | sort -V | tail -1)" = "$2" ]
