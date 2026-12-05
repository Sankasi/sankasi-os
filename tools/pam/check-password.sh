#!/bin/bash
# BL2289: the test PAM services' password check (pam_exec with expose_authtok): the password arrives on stdin, NUL terminated; PAM_USER
# is the user; $1 is the throwaway database of "user:password" lines. Exit 0 when the pair is in it, 1 otherwise.
# Never installed in the image or in any package.
db="$1"
IFS= read -r -d '' pw
[ -n "$PAM_USER" ] && [ -r "$db" ] || exit 1
while IFS= read -r line; do
    [ "${line%%:*}" = "$PAM_USER" ] && [ "${line#*:}" = "$pw" ] && exit 0
done < "$db"
exit 1
