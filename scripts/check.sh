#!/bin/sh
# Runs what every change must pass: the formatter, the build and the tests.
# KEYNOOK_KEYCHAIN_TESTS=1 ./scripts/check.sh also runs the test that uses the real login Keychain.
set -eu
cd "$(dirname "$0")/.."
swift format lint --strict --recursive Package.swift Sources Tests
swift build
swift test
