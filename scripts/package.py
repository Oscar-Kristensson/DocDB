import os
import platform
import subprocess
import time
import zipfile

import utils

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
        f"{DOCDB_BUILD}/docdb{utils.getBinExtension()}",
    )
    system = platform.system()
    if system == "Windows":
        print("Copied")
        utils.trydo.copy(
            "scripts/install.bat",
            f"{DOCDB_BUILD}/install.bat",
        )

    elif system == "Darwin":
        utils.trydo.copy(
            "scripts/install.sh",
            f"{DOCDB_BUILD}/install.sh",
        )
    elif system == "Linux":
        pass
    else:
        print(f"Running on {system}")

    utils.trydo.copy("README.md", f"{DOCDB_BUILD}/README.md")

    print("\tfinished")


def detectTargetInfo() -> tuple[str, str]:
    system = platform.system()
    machine = platform.machine().lower()

    if system == "Windows":
        os_name = "windows"
    elif system == "Darwin":
        os_name = "mac"
    elif system == "Linux":
        os_name = "linux"
    else:
        os_name = system or "Unknown"

    if machine in {"arm64", "aarch64"} or machine.startswith("arm"):
        arch_name = "arm64"
    elif machine in {"x86_64", "amd64", "i386", "i686", "x86"}:
        arch_name = "x86"
    else:
        arch_name = machine or "Unknown"

    return os_name, arch_name


def cargoBuild():
    try:
        result = utils.run(["cargo", "build", "--release", "-p", "cli"])

    except subprocess.CalledProcessError as e:
        print(f"Command failed with exit code {e.returncode}")


def compressFolder():
    os_name, arch_name = detectTargetInfo()
    output_path = f"{COMPILER_OUT}/docdb-{os_name}-{arch_name}"
    output_path_zip = f"{output_path}.zip"
    output_path_tar = f"{output_path}.tar"
    print(f"Compressing -> ZIP... to {output_path_zip}", end="")
    utils.zip_folder(
        f"{DOCDB_BUILD}",
        output_path_zip,
        compression=zipfile.ZIP_DEFLATED,
    )
    print("\tfinished")

    print(f"Compressing -> TAR... to {output_path_tar}", end="")
    utils.tar_folder(f"{DOCDB_BUILD}", output_path_tar, preset=9)
    print("\tfinished")


def package():
    print(utils.getInfo())
    start_time = time.perf_counter_ns()

    # Ensure that the CWD is correct
    FILEMUSTEXIST = "README.md"
    if not os.path.isfile(FILEMUSTEXIST):
        print(
            f"The current working directory must be in the same directory as {FILEMUSTEXIST} file"
        )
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
    print(f"Succesfully finished compressing in {round(duration) / 1e6} ms")

    duration = time.perf_counter_ns() - start_time
    print(f"Succesfully finished packaging in {round(duration) / 1e6} ms")
    print(
        f"The output can be found in {os.getcwd().replace('\\', '/') + '/' + COMPILER_OUT}"
    )


if __name__ == "__main__":
    package()
