# shellcheck shell=sh
# Terminal welcome banner (uwelcome). UWELCOME_SHOWN keeps a chained shell from
# greeting again. Only interactive shells on a terminal greet and set it: the
# COSMIC session is started through /etc/profile too (greetd sources it), and
# its terminals would all inherit it.

if [ -e ~/.config/no-show-user-motd ]; then
	mkdir -p ~/.config/uwelcome
	mv ~/.config/no-show-user-motd ~/.config/uwelcome/disabled 2>/dev/null
fi

# Skip for root: root shells (sudo su -, sudo -i) have no desktop session,
# and the portal lookup uwelcome makes can stall the prompt when the portal
# cannot start.
case $- in
*i*)
	if [ -t 1 ] && [ "$(id -u)" != "0" ] && [ -z "${UWELCOME_SHOWN-}" ]; then
		UWELCOME_SHOWN=1
		export UWELCOME_SHOWN
		uwelcome
	fi
	;;
esac
