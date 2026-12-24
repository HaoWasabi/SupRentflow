"use client"

import { useEffect, useState } from "react"
import { ChevronDown, ChevronUp, SlidersHorizontal, X } from "lucide-react"
import { Button } from "@/components/ui/button"
import { Label } from "@/components/ui/label"
import { useLanguageStore } from "@/zustand/language-tranlator"
import { amenityApi } from "../api/api-quan-ly-phong"
import { hasDetailFilters, type Amenity, type RoomDetailFilters, type SharingOption } from "../types/room-types"
import { MAX_FLOOR_OPTION, SHARING_OPTIONS, floorLabel } from "../utils/room-detail-labels"

interface RoomFilterPanelProps {
    value: RoomDetailFilters
    onChange: (next: RoomDetailFilters) => void
}

const selectClass =
    "h-9 w-full rounded-md border border-input bg-background px-2 text-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"

const toNumber = (raw: string): number | undefined => (raw === "" ? undefined : Number(raw))
const toBool = (raw: string): boolean | undefined => (raw === "" ? undefined : raw === "true")

export default function RoomFilterPanel({ value, onChange }: RoomFilterPanelProps) {
    const { language } = useLanguageStore()
    const vi = language === "vi"
    const [open, setOpen] = useState(false)
    const [catalog, setCatalog] = useState<Amenity[]>([])
    const active = hasDetailFilters(value)
    const activeCount = [
        value.viTriTang,
        value.soNguoi,
        value.soXe,
        value.toilet,
        value.nuoiThuCung,
        value.nhanXeDien,
        value.chungChu,
    ].filter((v) => v != null).length + (value.tienNghi?.length ?? 0)

    // Chỉ tải danh mục tiện nghi khi mở bảng lọc lần đầu.
    useEffect(() => {
        if (!open || catalog.length > 0) return
        let mounted = true
        amenityApi
            .list()
            .then((items) => {
                if (mounted) setCatalog(items)
            })
            .catch((err) => console.error("Error loading amenities:", err))
        return () => {
            mounted = false
        }
    }, [open, catalog.length])

    const set = <K extends keyof RoomDetailFilters>(key: K, v: RoomDetailFilters[K]) => {
        const next = { ...value, [key]: v }
        if (v === undefined) delete next[key]
        onChange(next)
    }

    const toggleAmenity = (id: number, checked: boolean) => {
        const current = value.tienNghi ?? []
        const next = checked ? [...current, id] : current.filter((x) => x !== id)
        set("tienNghi", next.length > 0 ? next : undefined)
    }

    const yesNo = (id: string, label: string, current: boolean | undefined, key: "nuoiThuCung" | "nhanXeDien" | "chungChu") => (
        <div className="space-y-1">
            <Label htmlFor={id} className="text-xs text-gray-600">{label}</Label>
            <select id={id} className={selectClass} value={current == null ? "" : String(current)} onChange={(e) => set(key, toBool(e.target.value))}>
                <option value="">{vi ? "Tất cả" : "Any"}</option>
                <option value="true">{vi ? "Có" : "Yes"}</option>
                <option value="false">{vi ? "Không" : "No"}</option>
            </select>
        </div>
    )

    return (
        <div className="space-y-3">
            <div className="flex flex-wrap items-center gap-2">
                <Button type="button" variant={active ? "default" : "outline"} size="sm" onClick={() => setOpen((o) => !o)} aria-expanded={open}>
                    <SlidersHorizontal className="h-4 w-4 mr-1" />
                    {vi ? "Lọc nâng cao" : "Advanced filters"}
                    {activeCount > 0 && <span className="ml-1 rounded-full bg-white/30 px-1.5 text-xs">{activeCount}</span>}
                    {open ? <ChevronUp className="h-4 w-4 ml-1" /> : <ChevronDown className="h-4 w-4 ml-1" />}
                </Button>
                {active && (
                    <Button type="button" variant="ghost" size="sm" onClick={() => onChange({})}>
                        <X className="h-4 w-4 mr-1" />
                        {vi ? "Xóa bộ lọc" : "Clear filters"}
                    </Button>
                )}
            </div>

            {open && (
                <div className="rounded-lg border bg-slate-50/60 p-3 space-y-3">
                    <div className="grid grid-cols-2 md:grid-cols-4 lg:grid-cols-7 gap-3">
                        <div className="space-y-1">
                            <Label htmlFor="filter_floor" className="text-xs text-gray-600">{vi ? "Vị trí" : "Floor"}</Label>
                            <select id="filter_floor" className={selectClass} value={value.viTriTang ?? ""} onChange={(e) => set("viTriTang", toNumber(e.target.value))}>
                                <option value="">{vi ? "Tất cả" : "Any"}</option>
                                {Array.from({ length: MAX_FLOOR_OPTION + 1 }, (_, floor) => (
                                    <option key={floor} value={floor}>{floorLabel(floor, language)}</option>
                                ))}
                            </select>
                        </div>
                        <div className="space-y-1">
                            <Label htmlFor="filter_people" className="text-xs text-gray-600">{vi ? "Số người (từ)" : "People (min)"}</Label>
                            <select id="filter_people" className={selectClass} value={value.soNguoi ?? ""} onChange={(e) => set("soNguoi", toNumber(e.target.value))}>
                                <option value="">{vi ? "Tất cả" : "Any"}</option>
                                {[1, 2, 3, 4, 5, 6].map((n) => <option key={n} value={n}>{n}+</option>)}
                            </select>
                        </div>
                        <div className="space-y-1">
                            <Label htmlFor="filter_vehicles" className="text-xs text-gray-600">{vi ? "Số xe (từ)" : "Vehicles (min)"}</Label>
                            <select id="filter_vehicles" className={selectClass} value={value.soXe ?? ""} onChange={(e) => set("soXe", toNumber(e.target.value))}>
                                <option value="">{vi ? "Tất cả" : "Any"}</option>
                                {[1, 2, 3, 4].map((n) => <option key={n} value={n}>{n}+</option>)}
                            </select>
                        </div>
                        <div className="space-y-1">
                            <Label htmlFor="filter_toilet" className="text-xs text-gray-600">Toilet</Label>
                            <select
                                id="filter_toilet"
                                className={selectClass}
                                value={value.toilet ?? ""}
                                onChange={(e) => set("toilet", (e.target.value || undefined) as SharingOption | undefined)}
                            >
                                <option value="">{vi ? "Tất cả" : "Any"}</option>
                                {SHARING_OPTIONS.map((o) => <option key={o.value} value={o.value}>{vi ? o.vi : o.en}</option>)}
                            </select>
                        </div>
                        {yesNo("filter_pets", vi ? "Thú cưng" : "Pets", value.nuoiThuCung, "nuoiThuCung")}
                        {yesNo("filter_ebike", vi ? "Xe điện" : "E-bikes", value.nhanXeDien, "nhanXeDien")}
                        {yesNo("filter_landlord", vi ? "Chung chủ" : "Live-in landlord", value.chungChu, "chungChu")}
                    </div>

                    <div className="space-y-1">
                        <p className="text-xs text-gray-600">{vi ? "Phải có đủ các tiện nghi:" : "Must have all of:"}</p>
                        {catalog.length === 0 ? (
                            <p className="text-xs text-gray-400">{vi ? "Đang tải tiện nghi..." : "Loading amenities..."}</p>
                        ) : (
                            <div className="flex flex-wrap gap-2">
                                {catalog.map((amenity) => {
                                    const checked = value.tienNghi?.includes(amenity.maTienNghi) ?? false
                                    return (
                                        <label
                                            key={amenity.maTienNghi}
                                            className={`cursor-pointer select-none rounded-full border px-3 py-1 text-xs ${checked ? "border-emerald-500 bg-emerald-50 text-emerald-700" : "bg-white text-gray-700"}`}
                                        >
                                            <input
                                                type="checkbox"
                                                className="sr-only"
                                                checked={checked}
                                                onChange={(e) => toggleAmenity(amenity.maTienNghi, e.target.checked)}
                                            />
                                            {amenity.tenTienNghi}
                                        </label>
                                    )
                                })}
                            </div>
                        )}
                    </div>
                </div>
            )}
        </div>
    )
}
