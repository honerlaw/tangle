import os.path

import requests

from ..models import Customer
from . import missing_sibling


def name(c: Customer) -> str:
    return os.path.basename(str(c)) + str(requests)
