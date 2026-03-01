"""conda-serviceinst: Thin conda plugin wrapper for serviceinst.

The actual cross-platform service logic lives in the `serviceinst` Rust crate.
This package just provides conda plugin hooks that shell out to the
`serviceinst` binary on install/uninstall.
"""

__version__ = "0.1.0"
