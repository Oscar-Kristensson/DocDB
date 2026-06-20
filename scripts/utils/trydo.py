import os
import shutil

def mkdir(path: str):
    if not os.path.exists(path): os.mkdir(path)


def copy(src, dest):
    if not os.path.exists(src):
        print(f"Could not copy {src} since it does not exist")
        quit()
        
    shutil.copy(src, dest)
