const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { execFile } = require('node:child_process');

const CSHARP_SCRIPT = `
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text;

public class QMEx {
    [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(int a,bool b,int p);
    [DllImport("kernel32.dll")] static extern bool ReadProcessMemory(IntPtr h,IntPtr a,byte[] b,int s,out int r);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
    [DllImport("kernel32.dll")] static extern int VirtualQueryEx(IntPtr h,IntPtr a,out MBI m,int l);
    [StructLayout(LayoutKind.Sequential)] public struct MBI {
        public IntPtr BaseAddress,AllocationBase; public uint AllocationProtect;
        public IntPtr RegionSize; public uint State,Protect,Type;
    }
    class Cand {
        public string key = "";
        public string uin = "";
        public string guid = "";
        public bool hasPairedUin = false;
    }
    static string TakePrintableAscii(string s) {
        var sb = new StringBuilder();
        foreach (char c in s) {
            if (c < 0x20 || c > 0x7e) break;
            sb.Append(c);
        }
        return sb.ToString();
    }
    static string ExtractValue(string line, string key) {
        int start = line.IndexOf(key, StringComparison.Ordinal);
        if (start < 0) return "";
        start += key.Length;
        int end = line.IndexOf(';', start);
        if (end < 0) end = line.IndexOf('&', start);
        if (end < 0) end = line.Length;
        return TakePrintableAscii(line.Substring(start, end - start)).Trim().Trim('"');
    }
    static string NormalizeUin(string s) {
        if (string.IsNullOrEmpty(s)) return "";
        string t = s.StartsWith("o") ? s.Substring(1) : s;
        t = t.TrimStart('0');
        if (t.Length < 5 || t.Length > 22) return "";
        foreach (char c in t) if (c < '0' || c > '9') return "";
        return t;
    }
    static string PickUin(string line) {
        string[] keys = { "qqmusic_uin=", "qm_hideuin=", "p_uin=", "ptui_loginuin=", "uin=", "uid=" };
        foreach (var k in keys) {
            string v = NormalizeUin(ExtractValue(line, k));
            if (!string.IsNullOrEmpty(v)) return v;
        }
        return "";
    }
    static bool IsSafeKey(string s) {
        if (string.IsNullOrEmpty(s) || s.Length < 16 || s.Length > 512) return false;
        foreach (char c in s) {
            bool ok = (c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') || c == '_' || c == '-' || c == '+' || c == '/' || c == '=';
            if (!ok) return false;
        }
        return true;
    }
    static bool IsSafeGuid(string s) {
        if (string.IsNullOrEmpty(s) || s.Length < 4 || s.Length > 64) return false;
        foreach (char c in s) {
            bool ok = (c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') || c == '_' || c == '-';
            if (!ok) return false;
        }
        return true;
    }
    static string JsonEscape(string s) {
        var sb = new StringBuilder();
        foreach (char c in s) {
            if (c < 0x20 || c > 0x7e) continue;
            if (c == '\\\\') sb.Append("\\\\\\\\");
            else if (c == '"') sb.Append("\\\\\\\"");
            else sb.Append(c);
        }
        return sb.ToString();
    }
    public static string Run() {
        string[] processNames = { "QQMusic", "qmbrowser" };
        string[] targets = { "qqmusic_key=", "qm_keyst=", "qqmusic_guid=" };
        byte[][] markers = new byte[targets.Length][];
        for (int i = 0; i < targets.Length; i++) markers[i] = Encoding.ASCII.GetBytes(targets[i]);

        var byKey = new Dictionary<string, Cand>(StringComparer.Ordinal);
        var uins = new HashSet<string>(StringComparer.Ordinal);
        var guids = new HashSet<string>(StringComparer.Ordinal);
        bool sawProcess = false;

        foreach (var processName in processNames) foreach (var p in Process.GetProcessesByName(processName)) {
            sawProcess = true;
            IntPtr h = OpenProcess(0x0410, false, p.Id);
            if (h == IntPtr.Zero) continue;
            try {
                IntPtr addr = IntPtr.Zero; MBI mbi;
                while (VirtualQueryEx(h, addr, out mbi, Marshal.SizeOf(typeof(MBI))) != 0) {
                    long sz = mbi.RegionSize.ToInt64();
                    if (mbi.State == 0x1000 && sz > 0 && sz < 50 * 1024 * 1024) {
                        uint p2 = mbi.Protect & 0xFF;
                        if (p2 == 2 || p2 == 4 || p2 == 6 || p2 == 0x20 || p2 == 0x40 || p2 == 0x60 || p2 == 0x80) {
                            byte[] buf = new byte[sz]; int rd;
                            if (ReadProcessMemory(h, mbi.BaseAddress, buf, buf.Length, out rd)) {
                                foreach (var mk in markers) {
                                    for (int i = 0; i <= rd - mk.Length; i++) {
                                        bool ok = true;
                                        for (int j = 0; j < mk.Length; j++) if (buf[i + j] != mk[j]) { ok = false; break; }
                                        if (!ok) continue;
                                        int start = Math.Max(0, i - 2000);
                                        int end = Math.Min(i + 2000, rd);
                                        string s = Encoding.UTF8.GetString(buf, start, end - start);
                                        var lines = s.Split(new[] { '\\r', '\\n', '\\0' }, StringSplitOptions.RemoveEmptyEntries);
                                        foreach (var rawLine in lines) {
                                            string line = TakePrintableAscii(rawLine);
                                            string u = PickUin(line);
                                            if (!string.IsNullOrEmpty(u)) uins.Add(u);
                                            string g = ExtractValue(line, "qqmusic_guid=");
                                            if (IsSafeGuid(g)) guids.Add(g);

                                            string k1 = ExtractValue(line, "qqmusic_key=");
                                            string k2 = ExtractValue(line, "qm_keyst=");
                                            string k = IsSafeKey(k1) ? k1 : (IsSafeKey(k2) ? k2 : "");
                                            if (string.IsNullOrEmpty(k)) continue;
                                            Cand c;
                                            if (!byKey.TryGetValue(k, out c)) {
                                                c = new Cand { key = k };
                                                byKey[k] = c;
                                            }
                                            if (!string.IsNullOrEmpty(u) && string.IsNullOrEmpty(c.uin)) { c.uin = u; c.hasPairedUin = true; }
                                            if (IsSafeGuid(g) && string.IsNullOrEmpty(c.guid)) { c.guid = g; }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    long next = addr.ToInt64() + sz;
                    if (next <= addr.ToInt64()) break;
                    addr = new IntPtr(next);
                }
            } finally {
                CloseHandle(h);
            }
        }
        if (!sawProcess) return "ERROR:not_running";
        if (byKey.Count == 0) return "ERROR:not_found";

        var list = new List<Cand>(byKey.Values);
        list.Sort((a, b) => {
            int pCmp = (b.hasPairedUin ? 1 : 0) - (a.hasPairedUin ? 1 : 0);
            if (pCmp != 0) return pCmp;
            int gCmp = (b.guid.Length > 0 ? 1 : 0) - (a.guid.Length > 0 ? 1 : 0);
            if (b.key.Length != a.key.Length) return b.key.Length - a.key.Length;
            return gCmp;
        });

        var sb = new StringBuilder();
        sb.Append("{\\"candidates\\":[");
        int maxC = Math.Min(list.Count, 12);
        for (int i = 0; i < maxC; i++) {
            if (i > 0) sb.Append(",");
            sb.Append("{\\"key\\":\\"" + JsonEscape(list[i].key) + "\\",\\"uin\\":\\"" + JsonEscape(list[i].uin) + "\\",\\"guid\\":\\"" + JsonEscape(list[i].guid) + "\\"}");
        }
        sb.Append("],\\"uins\\":[");
        int ui = 0;
        foreach (var u in uins) {
            if (ui >= 5) break;
            if (ui > 0) sb.Append(",");
            sb.Append("\\"" + JsonEscape(u) + "\\"");
            ui++;
        }
        sb.Append("],\\"guids\\":[");
        int gi = 0;
        foreach (var g in guids) {
            if (gi >= 5) break;
            if (gi > 0) sb.Append(",");
            sb.Append("\\"" + JsonEscape(g) + "\\"");
            gi++;
        }
        sb.Append("]}");
        return sb.ToString();
    }
}
`;

function extractUinFromCookie(cookie) {
  const s = String(cookie || '');
  const patterns = [
    /qqmusic_uin=o?(\d+)/i,
    /qm_hideuin=o?(\d+)/i,
    /p_uin=o?(\d+)/i,
    /(?:^|[;&\s])uin=o?(\d+)/i,
    /(?:^|[;&\s])uid=o?(\d+)/i,
    /ptui_loginuin=o?(\d+)/i,
  ];
  for (const re of patterns) {
    const m = s.match(re);
    if (m) {
      const cleaned = m[1].replace(/^o?0*/, '');
      if (cleaned) return cleaned;
    }
  }
  return '';
}

function extractGuidFromCookie(cookie) {
  const m = String(cookie || '').match(/qqmusic_guid=([^;&\s"]+)/i);
  return m ? m[1].trim() : '';
}

function buildSessionCookie(uin, key, guid) {
  return `qqmusic_uin=${uin}; qqmusic_key=${key}; qm_keyst=${key}; qqmusic_guid=${guid}`;
}

function parseExtractedCandidates(text) {
  const raw = String(text || '').trim();
  if (!raw || raw === 'ERROR:not_running') {
    return { ok: false, code: 'not_running', error: '未检测到正在运行的 QQ 音乐客户端，请打开并登录 QQ 音乐后重试（也可在设置中手动填写 Cookie 兜底）' };
  }
  if (raw === 'ERROR:not_found') {
    return { ok: false, code: 'not_found', error: '未在运行中的 QQ 音乐会话中检测到有效登录态，请确认已登录并在客户端播放一首歌曲后重试' };
  }
  if (raw.startsWith('ERROR:')) {
    return { ok: false, code: 'scan_error', error: '检测本机 QQ 音乐登录态失败，请重试或手动填写 Cookie' };
  }
  let data;
  try {
    data = JSON.parse(raw);
  } catch {
    return { ok: false, code: 'scan_error', error: '解析本机 QQ 音乐登录态失败，请重试或手动填写 Cookie' };
  }

  // Backward compatible with legacy single-cookie JSON payloads.
  if (typeof data?.cookie === 'string' && !Array.isArray(data?.candidates)) {
    const cookie = data.cookie.trim();
    if (!cookie || (!/qqmusic_key=[^;&\s]+/i.test(cookie) && !/qm_keyst=[^;&\s]+/i.test(cookie))) {
      return { ok: false, code: 'not_found', error: '未检测到有效的 QQ 音乐登录凭据，请打开 QQ 音乐登录后重试' };
    }
    const uin = extractUinFromCookie(cookie) || String(data?.uin || '').replace(/^o?0*/, '').trim();
    if (!/^\d{5,22}$/.test(uin)) {
      return { ok: false, code: 'uin_missing', error: '已检测到 QQ 音乐会话但缺少有效 UIN，请在客户端重新登录后重试' };
    }
    const guid = extractGuidFromCookie(cookie) || String(data?.guid || '').trim() || '10000';
    return { ok: true, source: 'qqmusic_process_memory', candidates: [{ cookie, guid, uin }] };
  }

  const rawCands = Array.isArray(data?.candidates) ? data.candidates : [];
  const globalUins = (Array.isArray(data?.uins) ? data.uins : []).filter((u) => /^\d{5,22}$/.test(String(u)));
  const globalGuids = (Array.isArray(data?.guids) ? data.guids : []).filter((g) => /^[A-Za-z0-9_-]{4,64}$/.test(String(g)));
  const defaultGuid = globalGuids[0] || '10000';

  const seen = new Set();
  const candidates = [];
  for (const c of rawCands) {
    const key = typeof c?.key === 'string' ? c.key.trim() : '';
    if (!/^[A-Za-z0-9_\-+/=]{16,512}$/.test(key)) continue;
    const pairedUin = typeof c?.uin === 'string' && /^\d{5,22}$/.test(c.uin.trim()) ? c.uin.trim() : '';
    const guid = typeof c?.guid === 'string' && /^[A-Za-z0-9_-]{4,64}$/.test(c.guid.trim()) ? c.guid.trim() : defaultGuid;
    const uinList = pairedUin ? [pairedUin, ...globalUins.filter((u) => u !== pairedUin)] : globalUins;
    for (const uin of uinList.slice(0, 2)) {
      const id = `${uin}:${key}`;
      if (seen.has(id)) continue;
      seen.add(id);
      candidates.push({ cookie: buildSessionCookie(uin, key, guid), guid, uin, keyLen: key.length });
    }
  }
  if (candidates.length === 0) {
    return { ok: false, code: 'uin_missing', error: '已检测到 QQ 音乐会话但缺少有效 UIN，请在客户端重新登录后重试' };
  }
  // Sort by longest key first (truncated memory fragments are shorter than live session keys).
  candidates.sort((a, b) => b.keyLen - a.keyLen);
  return {
    ok: true,
    source: 'qqmusic_process_memory',
    candidates: candidates.map(({ cookie, guid, uin }) => ({ cookie, guid, uin })),
  };
}

function parseExtractedPayload(text) {
  const res = parseExtractedCandidates(text);
  if (!res.ok) return res;
  const best = res.candidates[0];
  return { ok: true, source: res.source, cookie: best.cookie, guid: best.guid, uin: best.uin };
}

function extractCookieCandidates() {
  return new Promise((resolve) => {
    if (process.platform !== 'win32') {
      return resolve({ ok: false, code: 'platform_unsupported', error: '自动检测 QQ 音乐登录态目前仅支持 Windows' });
    }

    const psScript = `
Add-Type -TypeDefinition @"
${CSHARP_SCRIPT}
"@
Write-Output ([QMEx]::Run())
`;

    const tmpPs1 = path.join(os.tmpdir(), `oc_qm_scan_${process.pid}_${Date.now()}.ps1`);
    fs.writeFileSync(tmpPs1, psScript, 'utf8');

    execFile('powershell', ['-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', tmpPs1], { maxBuffer: 2 * 1024 * 1024, windowsHide: true }, (err, stdout) => {
      try { fs.unlinkSync(tmpPs1); } catch {}
      if (err) {
        return resolve({ ok: false, code: 'scan_error', error: '检测本机 QQ 音乐登录态失败（PowerShell 调用异常）' });
      }
      resolve(parseExtractedCandidates(stdout));
    });
  });
}

async function extractCookie() {
  const res = await extractCookieCandidates();
  if (!res.ok) return res;
  const best = res.candidates[0];
  return { ok: true, source: res.source, cookie: best.cookie, guid: best.guid, uin: best.uin };
}

module.exports = {
  extractCookie,
  extractCookieCandidates,
  extractUinFromCookie,
  extractGuidFromCookie,
  parseExtractedCandidates,
  parseExtractedPayload,
};
