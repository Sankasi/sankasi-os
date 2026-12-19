# Sankasi default shell prompt: neutral ink, compact like macOS Terminal.
case $- in *i*) ;; *) return;; esac
PS1='\u@\h \W \$ '
export PS1
