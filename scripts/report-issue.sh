#!/bin/sh
# report-issue.sh TITLE FILE: keep one open issue with this title in step with FILE.
# An empty FILE closes the issue. Needs gh with GH_TOKEN and GH_REPO.
set -eu

title=$1
report=$2

number=$(gh issue list --state open --search "in:title \"$title\"" --json number,title \
    --jq "map(select(.title == \"$title\")) | .[0].number // empty")

if [ ! -s "$report" ]; then
    [ -z "$number" ] || gh issue close "$number" --comment "Nichts mehr offen."
elif [ -z "$number" ]; then
    gh issue create --title "$title" --body-file "$report"
elif [ "$(gh issue view "$number" --json body --jq .body)" != "$(cat "$report")" ]; then
    gh issue edit "$number" --body-file "$report"
    # Editing a body notifies nobody; a comment does.
    gh issue comment "$number" --body "Der Bericht hat sich geändert."
fi
