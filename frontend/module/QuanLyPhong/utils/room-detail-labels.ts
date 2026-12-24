import type { GateLockOption, SharingOption } from "../types/room-types";

type Lang = "vi" | "en" | string;

export const SHARING_OPTIONS: { value: SharingOption; vi: string; en: string }[] = [
    { value: "rieng", vi: "Riêng", en: "Private" },
    { value: "chung", vi: "Chung", en: "Shared" },
    { value: "khong", vi: "Không có", en: "None" },
];

export const GATE_LOCK_OPTIONS: { value: GateLockOption; vi: string; en: string }[] = [
    { value: "vanTay", vi: "Vân tay", en: "Fingerprint" },
    { value: "theTu", vi: "Thẻ từ", en: "Key card" },
    { value: "chiaKhoa", vi: "Chìa khóa", en: "Key" },
    { value: "khong", vi: "Không có", en: "None" },
];

/** Tầng hiển thị trong ô chọn: 0 = trệt, 1..MAX_FLOOR = lầu. */
export const MAX_FLOOR_OPTION = 20;

export function floorLabel(floor: number | null | undefined, language: Lang): string {
    if (floor == null) return "";
    if (floor === 0) return language === "vi" ? "Trệt" : "Ground floor";
    return language === "vi" ? `Lầu ${floor}` : `Floor ${floor}`;
}

export function sharingLabel(value: string | null | undefined, language: Lang): string {
    const option = SHARING_OPTIONS.find((o) => o.value === value);
    return option ? (language === "vi" ? option.vi : option.en) : "";
}

export function gateLockLabel(value: string | null | undefined, language: Lang): string {
    const option = GATE_LOCK_OPTIONS.find((o) => o.value === value);
    return option ? (language === "vi" ? option.vi : option.en) : "";
}

export function yesNoLabel(value: boolean | null | undefined, language: Lang): string {
    if (value == null) return "";
    if (language === "vi") return value ? "Có" : "Không";
    return value ? "Yes" : "No";
}

/** Chỉ mở link https (khớp với kiểm tra ở backend), tránh `javascript:` khi render <a>. */
export function safeHttpsUrl(url: string | null | undefined): string | null {
    if (!url) return null;
    try {
        const parsed = new URL(url);
        return parsed.protocol === "https:" ? parsed.toString() : null;
    } catch {
        return null;
    }
}
