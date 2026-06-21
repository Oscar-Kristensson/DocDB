import os
import utils
import time
import shutil
import subprocess
import zipfile

BASE_PATH = "dist"
DOCDB_BUILD = f"{BASE_PATH}/docdb-build"
COMPILER_OUT = f"{BASE_PATH}/docdb-compiler"

def createFolderStructure():
    print("Making dirs...", end="")
    utils.trydo.mkdir(f"{BASE_PATH}/")
    utils.trydo.mkdir(f"{COMPILER_OUT}/")

    utils.trydo.mkdir(f"{DOCDB_BUILD}/")
    utils.trydo.mkdir(f"{DOCDB_BUILD}/assets")
    print("\tfinished")


def copyFiles():
    print("Copying files...", end="")
    utils.trydo.copy(
        f"target/release/cli{utils.getBinExtension()}",
        f"{DOCDB_BUILD}/docdb{utils.getBinExtension()}"
    )

    utils.trydo.copy(
        f"README.md",
        f"{DOCDB_BUILD}/README.md"
    )

    print("\tfinished")

def cargoBuild():
    try:
        result = utils.run(["cargo", "build", "--release", "-p", "cli"])

    except subprocess.CalledProcessError as e:
        print(f"Command failed with exit code {e.returncode}")

    

def compressFolder():
    print("Compressing -> ZIP...", end="")
    utils.zip_folder(f"{DOCDB_BUILD}", f"{COMPILER_OUT}/docdb.zip", compression=zipfile.ZIP_LZMA)
    print("\tfinished")

    print("Compressing -> TAR...", end="")
    utils.tar_folder(f"{DOCDB_BUILD}", f"{COMPILER_OUT}/docdb.tar", preset=9)
    print("\tfinished")



def package():
    print(utils.getInfo())
    start_time = time.perf_counter_ns()


    # Ensure that the CWD is correct
    FILEMUSTEXIST = "README.md"
    if not os.path.isfile(FILEMUSTEXIST):
        print(f"The current working directory must be in the same directory as {FILEMUSTEXIST} file")
        quit("")


    utils.printDivider("Creating application folder structure")
    createFolderStructure()
    
    utils.printDivider("Building binaries")
    cargoBuild()

    utils.printDivider("Preparing files")
    copyFiles()

    compressingFolder = time.perf_counter_ns()
    utils.printDivider("Compressing folders")
    compressFolder()
    duration = time.perf_counter_ns() - compressingFolder
    print(f"Succesfully finished compressing in {round(duration)/1e6} ms")


    duration = time.perf_counter_ns() - start_time
    print(f"Succesfully finished packaging in {round(duration)/1e6} ms")

    



if __name__ == "__main__":
    package()