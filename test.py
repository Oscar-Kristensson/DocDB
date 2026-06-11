from pathlib import Path

def print_directory_tree(dir_path: Path, prefix: str = "", ignore_list: set = None):
    """
    Recursively prints a visual text tree of the specified directory structure,
    skipping any files or folders specified in the ignore_list.
    """
    if ignore_list is None:
        ignore_list = set()

    try:
        # Filter out ignored items immediately while reading the directory
        items = [
            item for item in dir_path.iterdir() 
            if item.name not in ignore_list
        ]
        
        # Sort the remaining items: directories first, then files
        items.sort(key=lambda x: (x.is_file(), x.name.lower()))
        
    except PermissionError:
        print(f"{prefix}└── [Permission Denied]")
        return

    for index, item in enumerate(items):
        # Check if this is the last item in the filtered list
        is_last = (index == len(items) - 1)
        connector = "└── " if is_last else "├── "
        
        print(f"{prefix}{connector}{item.name}/" if item.is_dir() else f"{prefix}{connector}{item.name}")
        
        # Recursively scan subdirectories, passing the ignore list along
        if item.is_dir():
            new_prefix = prefix + ("    " if is_last else "│   ")
            print_directory_tree(item, new_prefix, ignore_list)

if __name__ == "__main__":
    target_directory = Path(".") 
    
    # Add any folder or file names you want to completely skip here
    folders_to_ignore = {
        ".git", 
        "target", 
        "__pycache__", 
        ".vscode", 
        "node_modules",
        ".DS_Store",  # Mac specific clutter file,
        "web"
    }
    
    print(f"\n📁 Structure for: {target_directory.resolve().name} (Ignoring: {', '.join(folders_to_ignore)})\n")
    print_directory_tree(target_directory, ignore_list=folders_to_ignore)