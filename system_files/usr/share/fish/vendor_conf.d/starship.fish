# From projectbluefin/common, changed (build_files/copied-files.txt)
# Starship makes the prompt of fish. Without it, the fish_prompt of
# vendor_functions.d does.
if command -q starship
    starship init fish | source
end
