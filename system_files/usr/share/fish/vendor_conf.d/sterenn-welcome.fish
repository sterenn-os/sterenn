# The welcome message of a terminal, once, as in
# /etc/profile.d/sterenn-welcome.sh
function fish_greeting
    if test (id -u) = 0; or set -q STERENN_WELCOME_SHOWN
        return
    end
    set -gx STERENN_WELCOME_SHOWN 1
    sterenn-welcome
end
