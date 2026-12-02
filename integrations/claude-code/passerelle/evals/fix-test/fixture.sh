#!/usr/bin/env bash
set -euo pipefail
mkdir -p tests
cat > invoice.py <<'PY'
def total(lines, vat=0.2):
    """Sum of quantity * unit price, plus VAT."""
    subtotal = sum(qty * price for qty, price in lines)
    return round(subtotal + subtotal * vat, 2)


def discount(amount, percent):
    """Amount after a percentage discount."""
    return round(amount - percent / 100, 2)
PY
cat > tests/test_invoice.py <<'PY'
import unittest
import sys, os
sys.path.insert(0, os.path.dirname(os.path.dirname(__file__)))
from invoice import total, discount


class InvoiceTest(unittest.TestCase):
    def test_total(self):
        self.assertEqual(total([(2, 10.0), (1, 5.0)]), 30.0)

    def test_discount(self):
        self.assertEqual(discount(200.0, 10), 180.0)


if __name__ == "__main__":
    unittest.main()
PY
