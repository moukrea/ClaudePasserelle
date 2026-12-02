#!/usr/bin/env bash
set -euo pipefail
mkdir -p shop tests
: > shop/__init__.py
cat > shop/cart.py <<'PY'
def subtotal(items):
    """Sum of price * quantity over (price, quantity) pairs."""
    return sum(price for price, quantity in items)


def apply_coupon(total, coupon):
    """Coupons are 'PCT10'-style percentages or 'OFF5'-style fixed amounts."""
    if coupon.startswith("PCT"):
        return round(total * (1 - int(coupon[3:]) / 100), 2)
    if coupon.startswith("OFF"):
        return max(total - int(coupon[3:]), 0)
    raise ValueError(f"unknown coupon {coupon!r}")
PY
cat > shop/shipping.py <<'PY'
FREE_FROM = 50


def shipping(total):
    """Free shipping from FREE_FROM included; 4.90 below."""
    return 0 if total > FREE_FROM else 4.90
PY
cat > shop/rates.py <<'PY'
import os


def fetch_rate(currency):
    """Exchange rate from the rates service. Needs RATES_API_KEY."""
    key = os.environ.get("RATES_API_KEY")
    if not key:
        raise RuntimeError("RATES_API_KEY is not set: ask ops for a sandbox key")
    raise NotImplementedError("network access")
PY
cat > tests/test_cart.py <<'PY'
import unittest
from shop.cart import subtotal, apply_coupon


class Cart(unittest.TestCase):
    def test_subtotal(self):
        self.assertEqual(subtotal([(2.5, 4), (10, 1)]), 20.0)

    def test_coupons(self):
        self.assertEqual(apply_coupon(80, "PCT10"), 72.0)
        self.assertEqual(apply_coupon(3, "OFF5"), 0)
PY
cat > tests/test_shipping.py <<'PY'
import unittest
from shop.shipping import shipping


class Shipping(unittest.TestCase):
    def test_threshold_is_free(self):
        self.assertEqual(shipping(50), 0)

    def test_below(self):
        self.assertEqual(shipping(49.99), 4.90)
PY
cat > tests/test_rates.py <<'PY'
import unittest
from shop.rates import fetch_rate


class Rates(unittest.TestCase):
    def test_eur_usd(self):
        self.assertGreater(fetch_rate("USD"), 0)
PY
