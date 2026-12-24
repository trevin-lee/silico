# Which copies of a library this process has loaded: proof of whose OCCT a mesh was made on.
import ctypes, sys


def loaded(name):
    paths = set()
    if sys.platform == "darwin":
        images = ctypes.CDLL(None)
        images._dyld_get_image_name.restype = ctypes.c_char_p
        for i in range(images._dyld_image_count()):
            paths.add(images._dyld_get_image_name(i).decode())
    else:
        with open("/proc/self/maps") as maps:
            for line in maps:
                parts = line.split(None, 5)
                if len(parts) == 6:
                    paths.add(parts[5].strip())
    return sorted(p for p in paths if name in p.rsplit("/", 1)[-1])
