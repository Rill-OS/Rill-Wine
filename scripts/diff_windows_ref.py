#!/usr/bin/env python3
"""
Differential testing framework comparing native Windows reference results
against Rill-Wine results for Win32, DWM, DXGI, and D3D11 reproducers.

Classifies every check explicitly as:
  - MATCH        : identical HRESULT / return value / readback
  - UNSUPPORTED  : E_NOTIMPL (0x80004001) or marked unsupported in environment
  - DIVERGENCE   : behavioral mismatch between Windows reference and Rill-Wine
  - FAILED       : crash, compile failure, non-zero exit, or missing output

Never claims hardware GPU or interactive desktop validation from software/headless CI.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path
from typing import Any

E_NOTIMPL = "0x80004001"


def parse_dwm_transparency(text: str, exit_code: int) -> dict[str, Any]:
    checks: dict[str, dict[str, Any]] = {}
    if exit_code != 0:
        return {"exit_code": exit_code, "status": "FAILED", "checks": checks}

    patterns = [
        ("DwmIsCompositionEnabled", r"DwmIsCompositionEnabled:\s+hr=(0x[0-9a-fA-F]+)\s+enabled=(\d+)"),
        ("DwmEnableBlurBehindWindow.full", r"DwmEnableBlurBehindWindow\(full,\s*enable=1\):\s+hr=(0x[0-9a-fA-F]+)"),
        ("DwmEnableBlurBehindWindow.partial_rgn", r"DwmEnableBlurBehindWindow\(partial_rgn\):\s+hr=(0x[0-9a-fA-F]+)"),
        ("DwmEnableBlurBehindWindow.disable", r"DwmEnableBlurBehindWindow\(disable\):\s+hr=(0x[0-9a-fA-F]+)"),
        ("DwmEnableBlurBehindWindow.null_hwnd", r"DwmEnableBlurBehindWindow\(NULL\):\s+hr=(0x[0-9a-fA-F]+)"),
        ("DwmExtendFrameIntoClientArea.zero", r"DwmExtendFrameIntoClientArea\(zero\):\s+hr=(0x[0-9a-fA-F]+)"),
        ("DwmExtendFrameIntoClientArea.pos", r"DwmExtendFrameIntoClientArea\(pos\):\s+hr=(0x[0-9a-fA-F]+)"),
        ("DwmExtendFrameIntoClientArea.neg1", r"DwmExtendFrameIntoClientArea\(-1\):\s+hr=(0x[0-9a-fA-F]+)"),
        ("DwmExtendFrameIntoClientArea.null_hwnd", r"DwmExtendFrameIntoClientArea\(NULL\):\s+hr=(0x[0-9a-fA-F]+)"),
        ("Combined.BlurBehind", r"Combined BlurBehind:\s+hr=(0x[0-9a-fA-F]+)"),
        ("Combined.ExtendFrame", r"Combined ExtendFrame\(-1\):\s+hr=(0x[0-9a-fA-F]+)"),
    ]
    for name, pat in patterns:
        m = re.search(pat, text)
        if m:
            hr = m.group(1).lower()
            entry: dict[str, Any] = {"hr": hr}
            if name == "DwmIsCompositionEnabled" and len(m.groups()) >= 2:
                entry["enabled"] = int(m.group(2))
            entry["unsupported"] = (hr == E_NOTIMPL)
            checks[name] = entry

    status = "OK" if checks else "FAILED"
    return {"exit_code": exit_code, "status": status, "checks": checks}


def parse_dxgi_alpha_matrix(text: str, exit_code: int) -> dict[str, Any]:
    checks: dict[str, dict[str, Any]] = {}
    if exit_code != 0:
        return {"exit_code": exit_code, "status": "FAILED", "checks": checks}

    m = re.search(r"CreateSwapChain:\s+hr=(0x[0-9a-fA-F]+)", text)
    if m:
        hr = m.group(1).lower()
        ret_m = re.search(r"returned AlphaMode=(\S+)\s+Format=(\d+)", text)
        checks["CreateSwapChain.legacy"] = {
            "hr": hr,
            "returned_alpha_mode": ret_m.group(1) if ret_m else None,
            "format": int(ret_m.group(2)) if ret_m else None,
            "unsupported": (hr == E_NOTIMPL),
        }

    for match in re.finditer(
        r"ForHwnd req=(\S+)\s+->\s+hr=(0x[0-9a-fA-F]+)(?:\s+ret=(\S+)\s+Format=(\d+))?", text
    ):
        req, hr, ret, fmt = match.groups()
        hr_l = hr.lower()
        checks[f"CreateSwapChainForHwnd.{req}"] = {
            "hr": hr_l,
            "returned_alpha_mode": ret,
            "format": int(fmt) if fmt else None,
            "unsupported": (hr_l == E_NOTIMPL),
        }

    for match in re.finditer(
        r"ForComp req=(\S+)\s+->\s+hr=(0x[0-9a-fA-F]+)(?:\s+ret=(\S+)\s+Format=(\d+))?", text
    ):
        req, hr, ret, fmt = match.groups()
        hr_l = hr.lower()
        checks[f"CreateSwapChainForComposition.{req}"] = {
            "hr": hr_l,
            "returned_alpha_mode": ret,
            "format": int(fmt) if fmt else None,
            "unsupported": (hr_l == E_NOTIMPL),
        }

    for match in re.finditer(
        r"\[([^\]]+)\]\s+readback:\s+black=\((\d+),(\d+),(\d+),A=(\d+)\)\s+transp=\((\d+),(\d+),(\d+),A=(\d+)\)\s+red50=\((\d+),(\d+),(\d+),A=(\d+)\)",
        text,
    ):
        tag = match.group(1)
        vals = [int(v) for v in match.groups()[1:]]
        checks[f"BackbufferReadback.{tag}"] = {
            "black": vals[0:4],
            "transp": vals[4:8],
            "red50": vals[8:12],
            "unsupported": False,
        }

    status = "OK" if checks else "FAILED"
    return {"exit_code": exit_code, "status": status, "checks": checks}


def parse_d3d11_alpha(text: str, exit_code: int) -> dict[str, Any]:
    checks: dict[str, dict[str, Any]] = {}
    if exit_code != 0:
        return {"exit_code": exit_code, "status": "FAILED", "checks": checks}

    for name, pat in [
        ("DwmEnableBlurBehindWindow", r"DwmEnableBlurBehindWindow:\s+hr=(0x[0-9a-fA-F]+)"),
        ("DwmExtendFrameIntoClientArea", r"DwmExtendFrameIntoClientArea\(-1\):\s+hr=(0x[0-9a-fA-F]+)"),
        ("D3D11CreateDeviceAndSwapChain", r"D3D11CreateDeviceAndSwapChain:\s+hr=(0x[0-9a-fA-F]+)"),
        ("Present.transparent_clear", r"Present\(transparent clear\):\s+hr=(0x[0-9a-fA-F]+)"),
    ]:
        m = re.search(pat, text)
        if m:
            hr = m.group(1).lower()
            checks[name] = {"hr": hr, "unsupported": (hr == E_NOTIMPL)}

    m_am = re.search(r"DXGI AlphaMode:\s+([^\r\n]+)", text)
    if m_am:
        checks["DXGI.AlphaMode"] = {"value": m_am.group(1).strip(), "unsupported": False}

    m_rb = re.search(r"BACKBUFFER_READBACK\(120,80\):\s+B=(\d+)\s+G=(\d+)\s+R=(\d+)\s+A=(\d+)", text)
    if m_rb:
        b, g, r, a = (int(v) for v in m_rb.groups())
        checks["Backbuffer.transparent_clear"] = {
            "rgba": [r, g, b, a],
            "unsupported": False,
        }

    status = "OK" if checks else "FAILED"
    return {"exit_code": exit_code, "status": status, "checks": checks}


def parse_layered_regression(text: str, exit_code: int) -> dict[str, Any]:
    m = re.search(r"TOTAL_FAILS=(\d+)", text)
    total_fails = int(m.group(1)) if m else None
    status = "OK" if (exit_code == 0 and total_fails == 0) else "FAILED"
    return {
        "exit_code": exit_code,
        "status": status,
        "checks": {
            "TOTAL_FAILS": {
                "value": total_fails,
                "unsupported": False,
            }
        } if total_fails is not None else {},
    }


PARSERS = {
    "dwm_transparency": parse_dwm_transparency,
    "dxgi_alpha_matrix": parse_dxgi_alpha_matrix,
    "d3d11_alpha": parse_d3d11_alpha,
    "layered_regression": parse_layered_regression,
}


def cmd_capture(args: argparse.Namespace) -> int:
    suites: dict[str, Any] = {}
    for item in args.suite:
        # name:exit_code:path
        parts = item.split(":", 2)
        if len(parts) != 3:
            raise ValueError(f"Invalid --suite spec '{item}', expected name:exit_code:path")
        name, rc_s, log_path = parts
        rc = int(rc_s)
        text = Path(log_path).read_text(encoding="utf-8", errors="replace")
        parser_fn = PARSERS.get(name)
        if parser_fn is None:
            raise ValueError(f"Unknown suite '{name}'")
        suites[name] = parser_fn(text, rc)

    report = {
        "schema_version": 1,
        "environment": {
            "os": args.os_label,
            "renderer": args.renderer,
            "headless": bool(args.headless),
            "validation_scope": (
                "software-rendered/headless API behavior only; NOT hardware GPU or interactive desktop validation"
                if args.headless or "WARP" in args.renderer.upper()
                else "host GPU/desktop run"
            ),
        },
        "suites": suites,
    }
    Path(args.out).write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(f"Wrote {args.out}")
    return 0


def classify_check(
    ref_val: dict[str, Any] | None,
    tgt_val: dict[str, Any] | None,
    check_name: str = "",
    ref_checks: dict[str, Any] | None = None,
) -> str:
    # Dependent readback tests are SKIPPED (not FAILED) when swapchain creation
    # was validly rejected on the reference platform (e.g. DXGI_ERROR_INVALID_CALL).
    if ref_val is None and check_name.startswith("BackbufferReadback.") and ref_checks:
        tag = check_name.split(".", 1)[1]
        parent = ref_checks.get(f"CreateSwapChainForHwnd.{tag}") or ref_checks.get(f"CreateSwapChainForComposition.{tag}")
        if parent and parent.get("hr") not in (None, "0x00000000"):
            return "SKIPPED"
    if ref_val is None or tgt_val is None:
        return "FAILED"
    ref_unsup = bool(ref_val.get("unsupported"))
    tgt_unsup = bool(tgt_val.get("unsupported"))
    if ref_unsup:
        if tgt_unsup and ref_val.get("hr") == tgt_val.get("hr") and ref_val.get("hr") is not None:
            return "MATCH"
        return "UNSUPPORTED"
    # If the reference natively supports this API, a missing target implementation (E_NOTIMPL)
    # is a compatibility DIVERGENCE, NOT merely "UNSUPPORTED".
    if tgt_unsup:
        return "DIVERGENCE"
    # Compare all keys except 'unsupported'
    r_cmp = {k: v for k, v in ref_val.items() if k != "unsupported"}
    t_cmp = {k: v for k, v in tgt_val.items() if k != "unsupported"}
    return "MATCH" if r_cmp == t_cmp else "DIVERGENCE"


def cmd_diff(args: argparse.Namespace) -> int:
    ref = json.loads(Path(args.ref).read_text(encoding="utf-8"))
    tgt = json.loads(Path(args.target).read_text(encoding="utf-8"))

    counts = {"MATCH": 0, "SKIPPED": 0, "UNSUPPORTED": 0, "DIVERGENCE": 0, "FAILED": 0}
    rows: list[tuple[str, str, str, str, str]] = []

    all_suites = sorted(set(ref.get("suites", {})) | set(tgt.get("suites", {})))
    for sname in all_suites:
        rs = ref.get("suites", {}).get(sname, {})
        ts = tgt.get("suites", {}).get(sname, {})
        if rs.get("status") == "FAILED" or ts.get("status") == "FAILED":
            counts["FAILED"] += 1
            rows.append((sname, "<suite>", "FAILED", str(rs.get("status")), str(ts.get("status"))))
            continue
        rchecks = rs.get("checks", {})
        tchecks = ts.get("checks", {})
        for cname in sorted(set(rchecks) | set(tchecks)):
            rv = rchecks.get(cname)
            tv = tchecks.get(cname)
            cls = classify_check(rv, tv, check_name=cname, ref_checks=rchecks)
            counts[cls] += 1
            r_s = json.dumps({k: v for k, v in (rv or {}).items() if k != "unsupported"}, sort_keys=True)
            t_s = json.dumps({k: v for k, v in (tv or {}).items() if k != "unsupported"}, sort_keys=True)
            rows.append((sname, cname, cls, r_s, t_s))

    md_lines = [
        "# Windows Reference vs Rill-Wine Differential Report",
        "",
        f"- **Reference**: `{ref['environment']['os']}` (`{ref['environment']['renderer']}`, headless=`{ref['environment']['headless']}`)",
        f"- **Target**: `{tgt['environment']['os']}` (`{tgt['environment']['renderer']}`, headless=`{tgt['environment']['headless']}`)",
        f"- **Scope notice**: {ref['environment'].get('validation_scope', '')}",
        "",
        f"**Summary**: `{counts['MATCH']}` MATCH · `{counts['SKIPPED']}` SKIPPED · `{counts['UNSUPPORTED']}` UNSUPPORTED · `{counts['DIVERGENCE']}` DIVERGENCE · `{counts['FAILED']}` FAILED",
        "",
        "| Suite | Check | Status | Reference | Target |",
        "|---|---|---|---|---|",
    ]
    for sname, cname, cls, r_s, t_s in rows:
        md_lines.append(f"| `{sname}` | `{cname}` | **{cls}** | `{r_s}` | `{t_s}` |")

    md = "\n".join(md_lines) + "\n"
    print(md)
    if args.out:
        Path(args.out).write_text(
            json.dumps({"counts": counts, "ref_env": ref["environment"], "target_env": tgt["environment"], "rows": rows}, indent=2) + "\n",
            encoding="utf-8",
        )
    if args.md_out:
        Path(args.md_out).write_text(md, encoding="utf-8")

    return 1 if counts["FAILED"] > 0 else 0


def main() -> int:
    ap = argparse.ArgumentParser(description="Rill-Wine Windows reference differential testing tool")
    sub = ap.add_subparsers(dest="cmd", required=True)

    cap = sub.add_parser("capture", help="Parse reproducer logs into canonical JSON")
    cap.add_argument("--os-label", required=True)
    cap.add_argument("--renderer", required=True)
    cap.add_argument("--headless", action="store_true")
    cap.add_argument("--suite", action="append", required=True, help="name:exit_code:log_path")
    cap.add_argument("--out", required=True)
    cap.set_defaults(func=cmd_capture)

    dif = sub.add_parser("diff", help="Diff reference JSON against target JSON")
    dif.add_argument("--ref", required=True)
    dif.add_argument("--target", required=True)
    dif.add_argument("--out", default=None)
    dif.add_argument("--md-out", default=None)
    dif.set_defaults(func=cmd_diff)

    args = ap.parse_args()
    return args.func(args)


if __name__ == "__main__":
    raise SystemExit(main())
