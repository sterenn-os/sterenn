# shellcheck shell=sh
# What a terminal says of a missing command: how to add it when Homebrew or
# our developer tools have it (sterenn-command-not-found), else the shell's
# usual message. Only in interactive shells, not in scripts. fish has the same
# in its vendor_functions.d.
case $- in
*i*)
	# bash runs it in a subshell: without it there, the command (not a
	# function of its name) gets the shell's own message
	command_not_found_handle() {
		/usr/libexec/sterenn-command-not-found "$1" || {
			unset -f command_not_found_handle
			command -- "$@"
		}
		return 127
	}
	# zsh
	command_not_found_handler() {
		/usr/libexec/sterenn-command-not-found "$1" ||
			printf 'zsh: command not found: %s\n' "$1" >&2
		return 127
	}
	;;
esac
