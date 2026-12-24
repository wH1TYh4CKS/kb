#!/bin/sh
# Runs kb in a throw-away folder with two invented documents. Needs `kb` on PATH.
# No model, no GPU, no network. Your own ~/spaces is not touched.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
KB_ROOT=$(mktemp -d)
export KB_ROOT KB_WHO=demo
trap 'rm -rf "$KB_ROOT"' EXIT
mkdir "$KB_ROOT/alpha" "$KB_ROOT/beta"

echo '$ kb --space alpha import launch-plan.md'
kb --space alpha import "$here/docs/launch-plan.md" --doc plans/launch
echo '$ kb --space alpha get plans/launch'
kb --space alpha get plans/launch | sed 's/\t[0-9TZ:.-]*\t/\t<time>\t/'
echo '$ kb --space alpha find payment'
kb --space alpha find payment
echo '$ kb --space alpha get plans/launch#risks'
kb --space alpha get plans/launch#risks 2>/dev/null

ts=$(kb --space alpha get plans/launch#risks 2>&1 >/dev/null | sed -n 's/^updated_at=//p')
echo '$ echo "Approval expected on Friday." | kb --space alpha put plans/launch#risks --if-updated $TS'
echo "Approval expected on Friday." | kb --space alpha put plans/launch#risks --if-updated "$ts" | sed 's/updated_at=.*/updated_at=<time>/'
echo '$ the same put again with the old $TS (someone wrote in between)'
rc=0; msg=$(echo "Second writer." | kb --space alpha put plans/launch#risks --if-updated "$ts" 2>&1) || rc=$?
echo "$msg" | sed 's/(now updated_at=[^)]*)/(now updated_at=<time>)/;s/--if-updated [0-9TZ:.-]*$/--if-updated <time>/'
echo "exit code $rc"
echo '$ kb --space beta import release-notes.md --doc reports/notes   # reports/ is public'
kb --space beta import "$here/docs/release-notes.md" --doc reports/notes
echo '$ kb --space alpha find --all-public offline'
kb --space alpha find --all-public offline
echo '$ kb --space alpha page plans/launch   # one HTML page for people'
kb --space alpha page plans/launch | sed "s|$KB_ROOT|<root>|"
echo '$ kb --space beta get alpha:plans/launch   # alpha is private to alpha'
kb --space beta get alpha:plans/launch || echo "exit code $?"
