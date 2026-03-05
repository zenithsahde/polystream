#!/usr/bin/env python3
import json
import sys

from src.core.decoder import TransactionDecoder


if __name__ == "__main__":
    tx_input = sys.argv[1] if len(sys.argv) > 1 else ""
    decoder = TransactionDecoder()
    result = decoder.decode(tx_input)
    print(json.dumps([o.__dict__ for o in result]) if result else "null")
