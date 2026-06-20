import os
import utils

import shutil
import subprocess
import zipfile

BASE_PATH = "target"
def createFolderStructure():
    print("Making dirs...", end="")
    utils.trydo.mkdir(f"{BASE_PATH}/dist/")

    utils.trydo.mkdir(f"{BASE_PATH}/build/")
    utils.trydo.mkdir(f"{BASE_PATH}/build/assets")
    print("\tfinished")


def copyFiles():
    print("Copying files...", end="")
    utils.trydo.copy(
        f"target/release/cli{utils.getBinExtension()}",
        f"{BASE_PATH}/build/docdb{utils.getBinExtension()}"
    )

    utils.trydo.copy(
        f"README.md",
        f"{BASE_PATH}/build/README.md"
    )

    print("\tfinished")

def cargoBuild():
    try:
        result = utils.run(["cargo", "build", "--release", "-p", "cli"])

    except subprocess.CalledProcessError as e:
        print(f"Command failed with exit code {e.returncode}")

    

def compressFolder():
    utils.zip_folder(f"{BASE_PATH}/build", f"{BASE_PATH}/dist/docdb.zip", compression=zipfile.ZIP_LZMA)
    utils.tar_folder(f"{BASE_PATH}/build", f"{BASE_PATH}/dist/docdb.tar", preset=9)





def package():
    print(utils.getInfo())
    # Ensure that the CWD is correct
    FILEMUSTEXIST = "README.md"
    if not os.path.isfile(FILEMUSTEXIST):
        print(f"The current working directory must be in the same directory as {FILEMUSTEXIST} file")
        quit("")


    utils.printDivider("Creating application folder structure")
    createFolderStructure()
    
    cargoBuild()

    copyFiles()

    compressFolder()

    



if __name__ == "__main__":
    package()