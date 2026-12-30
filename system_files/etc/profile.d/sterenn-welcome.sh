# shellcheck shell=sh
# The welcome message of a terminal. STERENN_WELCOME_SHOWN keeps a chained
# shell from greeting again. Only interactive shells on a terminal greet and
# set it: the COSMIC session is started through /etc/profile too (greetd
# sources it), and its terminals would all inherit it. Not for root, whose
# shells (sudo -i) are opened from a terminal that has greeted.
case $- in
*i*)
	if [ -t 1 ] && [ "$(id -u)" != "0" ] && [ -z "${STERENN_WELCOME_SHOWN-}" ]; then
		STERENN_WELCOME_SHOWN=1
		export STERENN_WELCOME_SHOWN
		sterenn-welcome
	fi
	;;
esac
