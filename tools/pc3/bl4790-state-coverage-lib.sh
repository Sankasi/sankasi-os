#!/usr/bin/env bash
# BL4790: the apps tour's state-coverage verdict, kept in its own file so tests can
# source and drive it without executing the tour body. A named state whose capture
# never established (pixels identical to the default screen, or no capture at all)
# is kept as evidence but fails the tour, so a state that does nothing is a loud
# finding for the review, never a second default frame passed off as a state.
bl4790_state_fail() {
  [ "$#" -eq 0 ] && return 0
  echo "tour-apps: FAIL state coverage — $# state capture(s) identical to the default screen:" >&2
  local u
  for u in "$@"; do echo "tour-apps:   $u" >&2; done
  return 1
}
