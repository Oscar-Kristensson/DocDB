#!/bin/bash
#
# Adds the folder this script is run from to your PATH, persistently,
# by appending an export line to your shell's config file.
#
# Usage:
#   cd /path/you/want/on/PATH
#   /path/to/add_to_path.sh
#
# Then open a new terminal tab/window (or run: source ~/.zshrc) for it
# to take effect.

set -e

NEWDIR="$(pwd)"

# Figure out which config file to use based on the current shell.
SHELL_NAME="$(basename "$SHELL")"
case "$SHELL_NAME" in
    zsh)
        CONFIG_FILE="$HOME/.zshrc"
        ;;
    bash)
        # macOS Terminal treats bash as a login shell by default, so
        # .bash_profile is the one that actually gets read on startup.
        if [ -f "$HOME/.bash_profile" ]; then
            CONFIG_FILE="$HOME/.bash_profile"
        else
            CONFIG_FILE="$HOME/.bashrc"
        fi
        ;;
    *)
        echo "Unrecognized shell '$SHELL_NAME'. Defaulting to ~/.zshrc."
        CONFIG_FILE="$HOME/.zshrc"
        ;;
esac

# Make sure the config file exists.
touch "$CONFIG_FILE"

# Skip if this directory is already referenced in the config file.
if grep -qF "$NEWDIR" "$CONFIG_FILE"; then
    echo "\"$NEWDIR\" already appears in $CONFIG_FILE. Nothing to do."
    exit 0
fi

# Append the export line.
{
    echo ""
    echo "# Added by install.sh (the docdb installation script) on $(date)"
    echo "export PATH=\"$NEWDIR:\$PATH\""
} >> "$CONFIG_FILE"

echo "Added \"$NEWDIR\" to PATH in $CONFIG_FILE."
echo "Run 'source $CONFIG_FILE' or open a new terminal window for it to take effect."