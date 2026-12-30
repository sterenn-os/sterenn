# What a terminal says of a missing command, as in
# /etc/profile.d/sterenn-command-not-found.sh
function fish_command_not_found
    status is-interactive
    and /usr/libexec/sterenn-command-not-found $argv[1]
    or __fish_default_command_not_found_handler $argv
end
