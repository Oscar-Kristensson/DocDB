import os
import subprocess
import sys
import os
import zipfile
import tarfile

def getInfo() -> str:
    cwd = os.getcwd()

    return f"""
Working Dir: {cwd}
"""



def run(list: list[str]):
    print(f"Running: {zip(list)}")
    return subprocess.run(list, capture_output=False, text=True, check=True)


def printDivider(title, width=80, fill="="):
    text = f" {title} "
    if len(text) >= width:
        print(text)
        return

    remaining = width - len(text)
    left = remaining // 2
    right = remaining - left

    print(f"{fill * left}{text}{fill * right}")



def getBinExtension() -> str:
    if sys.platform.startswith("win"):
        return ".exe"
    return ""



def forEachFile(folder_path, callback):
    for root, dirs, files in os.walk(folder_path):
        for file in files:
            # Create the full absolute path to the file
            file_path = os.path.join(root, file)
            
            # Create a relative path so the zip doesn't contain your entire C:\Users\... structure
            relative_path = os.path.relpath(file_path, folder_path)
            callback(file_path, relative_path)

            
def zip_folder(folder_path, output_zip_path, mode = 'w', compression = zipfile.ZIP_DEFLATED):
    with zipfile.ZipFile(output_zip_path, mode, compression) as zipf:
        forEachFile(folder_path, lambda file_path, relative_path: zipf.write(file_path, relative_path))


def tar_folder(folder_path, output_zip_path, mode = 'w:xz', preset = 9):
    with tarfile.open(output_zip_path, mode, preset = preset) as tar:
        forEachFile(folder_path, lambda file_path, relative_path: tar.add(file_path, relative_path))
