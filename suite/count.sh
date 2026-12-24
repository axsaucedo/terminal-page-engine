#!/bin/sh
# Commits by what they touch: the product first, else its checks, else records.
git log --no-merges --format=@%h --name-only | awk '
  function add() { if (seen) n[kind]++ }
  /^@/ { add(); seen = 1; kind = "records"; next }
  /^(src\/|Cargo|build\.rs)/ { kind = "product" }
  /^(suite|holdout)\// { if (kind != "product") kind = "checks" }
  END { add(); printf "product %d\nchecks  %d\nrecords %d\n", n["product"], n["checks"], n["records"] }'
