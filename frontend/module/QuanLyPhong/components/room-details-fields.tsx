"use client"

import { useEffect, useState } from "react"
import { Plus, X } from "lucide-react"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import { Textarea } from "@/components/ui/textarea"
import { useConfirm } from "@/components/confirm-dialog"
import { useLanguageStore } from "@/zustand/language-tranlator"
import { useCan } from "@/zustand/permission-store"
import { amenityApi } from "../api/api-quan-ly-phong"
import type { Amenity, GateLockOption, RoomDetails, SharingOption } from "../types/room-types"
import {
    GATE_LOCK_OPTIONS,
    MAX_FLOOR_OPTION,
    SHARING_OPTIONS,
    floorLabel,
} from "../utils/room-detail-labels"

interface RoomDetailsFieldsProps {
    value: RoomDetails
    onChange: (next: RoomDetails) => void
    amenityIds: number[]
    onAmenityIdsChange: (ids: number[]) => void
    onError?: (message: string) => void
}

const selectClass =
    "h-9 w-full rounded-md border border-input bg-background px-3 text-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"

const toNumberOrNull = (raw: string): number | null => {
    if (raw.trim() === "") return null
    const n = Number(raw)
    return Number.isFinite(n) ? n : null
}

const toBoolOrNull = (raw: string): boolean | null => (raw === "" ? null : raw === "true")

const toTextOrNull = (raw: string): string | null => (raw.trim() === "" ? null : raw)

export default function RoomDetailsFields({
    value,
    onChange,
    amenityIds,
    onAmenityIdsChange,
    onError,
}: RoomDetailsFieldsProps) {
    const { language } = useLanguageStore()
    const vi = language === "vi"
    const { confirm: askConfirm, ConfirmDialog } = useConfirm()
    const [catalog, setCatalog] = useState<Amenity[]>([])
    const [catalogLoading, setCatalogLoading] = useState(true)
    const [newAmenity, setNewAmenity] = useState("")
    const [adding, setAdding] = useState(false)
    // Thêm / xóa tiện nghi trong danh mục cần rooms.update (chọn tiện nghi cho phòng thì không).
    const canManageAmenities = useCan("rooms.update")

    useEffect(() => {
        let active = true
        amenityApi
            .list()
            .then((items) => {
                if (active) setCatalog(items)
            })
            .catch((err) => {
                if (active) onError?.(err instanceof Error ? err.message : String(err))
            })
            .finally(() => {
                if (active) setCatalogLoading(false)
            })
        return () => {
            active = false
        }
        // onError chỉ dùng để báo lỗi, không cần tải lại khi hàm đổi
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [])

    const set = <K extends keyof RoomDetails>(key: K, v: RoomDetails[K]) => onChange({ ...value, [key]: v })

    const toggleAmenity = (id: number, checked: boolean) => {
        onAmenityIdsChange(checked ? [...amenityIds, id] : amenityIds.filter((x) => x !== id))
    }

    const handleAddAmenity = async () => {
        const name = newAmenity.trim()
        if (!name) return
        setAdding(true)
        try {
            const created = await amenityApi.create(name)
            setCatalog((prev) => [...prev, created])
            onAmenityIdsChange([...amenityIds, created.maTienNghi])
            setNewAmenity("")
        } catch (err) {
            onError?.(err instanceof Error ? err.message : String(err))
        } finally {
            setAdding(false)
        }
    }

    const handleRemoveAmenity = async (amenity: Amenity) => {
        const ok = await askConfirm({
            message: vi
                ? `Xóa tiện nghi "${amenity.tenTienNghi}"? Tiện nghi này sẽ bị bỏ khỏi mọi phòng đang dùng.`
                : `Delete amenity "${amenity.tenTienNghi}"? It will be removed from every room.`,
            destructive: true,
        })
        if (!ok) return
        try {
            await amenityApi.remove(amenity.maTienNghi)
            setCatalog((prev) => prev.filter((a) => a.maTienNghi !== amenity.maTienNghi))
            onAmenityIdsChange(amenityIds.filter((x) => x !== amenity.maTienNghi))
        } catch (err) {
            onError?.(err instanceof Error ? err.message : String(err))
        }
    }

    const sharingSelect = (
        id: string,
        label: string,
        current: SharingOption | null,
        onSelect: (v: SharingOption | null) => void,
    ) => (
        <div className="space-y-1">
            <Label htmlFor={id} className="text-xs font-semibold text-gray-700">{label}</Label>
            <select
                id={id}
                className={selectClass}
                value={current ?? ""}
                onChange={(e) => onSelect((e.target.value || null) as SharingOption | null)}
            >
                <option value="">{vi ? "Chưa chọn" : "Not set"}</option>
                {SHARING_OPTIONS.map((o) => (
                    <option key={o.value} value={o.value}>{vi ? o.vi : o.en}</option>
                ))}
            </select>
        </div>
    )

    const yesNoSelect = (
        id: string,
        label: string,
        current: boolean | null,
        onSelect: (v: boolean | null) => void,
    ) => (
        <div className="space-y-1">
            <Label htmlFor={id} className="text-xs font-semibold text-gray-700">{label}</Label>
            <select
                id={id}
                className={selectClass}
                value={current == null ? "" : String(current)}
                onChange={(e) => onSelect(toBoolOrNull(e.target.value))}
            >
                <option value="">{vi ? "Chưa chọn" : "Not set"}</option>
                <option value="true">{vi ? "Có" : "Yes"}</option>
                <option value="false">{vi ? "Không" : "No"}</option>
            </select>
        </div>
    )

    return (
        <div className="space-y-4">
            {/* Vị trí & sức chứa */}
            <div className="bg-white rounded-xl p-4 border border-sky-100 shadow-sm">
                <h4 className="font-bold text-base text-gray-900 mb-3">
                    {vi ? "Vị trí & tiện ích chung" : "Location & shared facilities"}
                </h4>
                <div className="grid grid-cols-2 md:grid-cols-3 gap-3">
                    <div className="space-y-1">
                        <Label htmlFor="vi_tri_tang" className="text-xs font-semibold text-gray-700">
                            {vi ? "Vị trí" : "Floor"}
                        </Label>
                        <select
                            id="vi_tri_tang"
                            className={selectClass}
                            value={value.viTriTang ?? ""}
                            onChange={(e) => set("viTriTang", toNumberOrNull(e.target.value))}
                        >
                            <option value="">{vi ? "Chưa chọn" : "Not set"}</option>
                            {Array.from({ length: MAX_FLOOR_OPTION + 1 }, (_, floor) => (
                                <option key={floor} value={floor}>{floorLabel(floor, language)}</option>
                            ))}
                            {value.viTriTang != null && value.viTriTang > MAX_FLOOR_OPTION && (
                                <option value={value.viTriTang}>{floorLabel(value.viTriTang, language)}</option>
                            )}
                        </select>
                    </div>
                    <div className="space-y-1">
                        <Label htmlFor="so_luong_xe" className="text-xs font-semibold text-gray-700">
                            {vi ? "Số lượng xe" : "Vehicles allowed"}
                        </Label>
                        <Input
                            id="so_luong_xe"
                            type="number"
                            min="0"
                            max="100"
                            value={value.soLuongXe ?? ""}
                            onChange={(e) => set("soLuongXe", toNumberOrNull(e.target.value))}
                            className="h-9 text-sm"
                        />
                    </div>
                    {sharingSelect("toilet", vi ? "Toilet" : "Toilet", value.toilet, (v) => set("toilet", v))}
                    {sharingSelect("de_xe", vi ? "Để xe" : "Parking", value.deXe, (v) => set("deXe", v))}
                    {sharingSelect("san_phoi", vi ? "Sân phơi" : "Drying area", value.sanPhoi, (v) => set("sanPhoi", v))}
                    <div className="space-y-1">
                        <Label htmlFor="khoa_cong" className="text-xs font-semibold text-gray-700">
                            {vi ? "Khóa cổng" : "Gate lock"}
                        </Label>
                        <select
                            id="khoa_cong"
                            className={selectClass}
                            value={value.khoaCong ?? ""}
                            onChange={(e) => set("khoaCong", (e.target.value || null) as GateLockOption | null)}
                        >
                            <option value="">{vi ? "Chưa chọn" : "Not set"}</option>
                            {GATE_LOCK_OPTIONS.map((o) => (
                                <option key={o.value} value={o.value}>{vi ? o.vi : o.en}</option>
                            ))}
                        </select>
                    </div>
                    <div className="space-y-1">
                        <Label htmlFor="gio_giac" className="text-xs font-semibold text-gray-700">
                            {vi ? "Giờ giấc" : "Curfew"}
                        </Label>
                        <Input
                            id="gio_giac"
                            maxLength={100}
                            list="gio_giac_suggestions"
                            placeholder={vi ? "Tự do / Đóng cổng 23h" : "Free / Gate closes 11pm"}
                            value={value.gioGiac ?? ""}
                            onChange={(e) => set("gioGiac", toTextOrNull(e.target.value))}
                            className="h-9 text-sm"
                        />
                        <datalist id="gio_giac_suggestions">
                            <option value="Tự do" />
                            <option value="Đóng cổng 22h" />
                            <option value="Đóng cổng 23h" />
                        </datalist>
                    </div>
                </div>
            </div>

            {/* Điều kiện thuê */}
            <div className="bg-white rounded-xl p-4 border border-rose-100 shadow-sm">
                <h4 className="font-bold text-base text-gray-900 mb-3">
                    {vi ? "Điều kiện thuê" : "Rental terms"}
                </h4>
                <div className="grid grid-cols-2 md:grid-cols-3 gap-3">
                    {yesNoSelect("nuoi_thu_cung", vi ? "Nuôi thú cưng" : "Pets allowed", value.nuoiThuCung, (v) => set("nuoiThuCung", v))}
                    {yesNoSelect("nhan_xe_dien", vi ? "Nhận xe điện" : "E-bikes allowed", value.nhanXeDien, (v) => set("nhanXeDien", v))}
                    {yesNoSelect("chung_chu", vi ? "Chung chủ" : "Live-in landlord", value.chungChu, (v) => set("chungChu", v))}
                    <div className="space-y-1">
                        <Label htmlFor="coc_giu_cho" className="text-xs font-semibold text-gray-700">
                            {vi ? "Cọc giữ chỗ (VND)" : "Holding deposit (VND)"}
                        </Label>
                        <Input
                            id="coc_giu_cho"
                            type="number"
                            min="0"
                            step="1000"
                            value={value.cocGiuCho ?? ""}
                            onChange={(e) => set("cocGiuCho", toNumberOrNull(e.target.value))}
                            className="h-9 text-sm"
                        />
                    </div>
                    <div className="space-y-1">
                        <Label htmlFor="hen_don_vao" className="text-xs font-semibold text-gray-700">
                            {vi ? "Hẹn dọn vào (ngày)" : "Move-in within (days)"}
                        </Label>
                        <Input
                            id="hen_don_vao"
                            type="number"
                            min="0"
                            max="365"
                            value={value.henDonVaoNgay ?? ""}
                            onChange={(e) => set("henDonVaoNgay", toNumberOrNull(e.target.value))}
                            className="h-9 text-sm"
                        />
                    </div>
                </div>
            </div>

            {/* Tiện nghi */}
            <div className="bg-white rounded-xl p-4 border border-emerald-100 shadow-sm">
                <h4 className="font-bold text-base text-gray-900 mb-3">
                    {vi ? "Tiện nghi" : "Amenities"}
                </h4>
                {catalogLoading ? (
                    <p className="text-sm text-gray-500">{vi ? "Đang tải tiện nghi..." : "Loading amenities..."}</p>
                ) : (
                    <div className="grid grid-cols-2 md:grid-cols-4 gap-2">
                        {catalog.map((amenity) => (
                            <div key={amenity.maTienNghi} className="flex items-center gap-2 rounded-md border px-2 py-1.5">
                                <input
                                    id={`amenity_${amenity.maTienNghi}`}
                                    type="checkbox"
                                    className="h-4 w-4 accent-emerald-600"
                                    checked={amenityIds.includes(amenity.maTienNghi)}
                                    onChange={(e) => toggleAmenity(amenity.maTienNghi, e.target.checked)}
                                />
                                <label htmlFor={`amenity_${amenity.maTienNghi}`} className="flex-1 min-w-0 truncate text-sm">
                                    {amenity.tenTienNghi}
                                </label>
                                {canManageAmenities && !amenity.macDinh && (
                                    <button
                                        type="button"
                                        onClick={() => handleRemoveAmenity(amenity)}
                                        className="text-gray-400 hover:text-red-600"
                                        aria-label={vi ? `Xóa tiện nghi ${amenity.tenTienNghi}` : `Delete amenity ${amenity.tenTienNghi}`}
                                    >
                                        <X className="h-3.5 w-3.5" />
                                    </button>
                                )}
                            </div>
                        ))}
                    </div>
                )}
                {canManageAmenities && (
                <div className="mt-3 flex gap-2">
                    <Input
                        maxLength={80}
                        placeholder={vi ? "Thêm tiện nghi khác (vd: Máy nước nóng năng lượng mặt trời)" : "Add another amenity"}
                        value={newAmenity}
                        onChange={(e) => setNewAmenity(e.target.value)}
                        onKeyDown={(e) => {
                            // Enter trong ô này không được submit form phòng
                            if (e.key === "Enter") {
                                e.preventDefault()
                                void handleAddAmenity()
                            }
                        }}
                        className="h-9 text-sm"
                    />
                    <Button type="button" variant="outline" size="sm" disabled={adding || !newAmenity.trim()} onClick={handleAddAmenity}>
                        <Plus className="h-4 w-4 mr-1" />
                        {vi ? "Thêm" : "Add"}
                    </Button>
                </div>
                )}
            </div>

            {/* Mô tả thêm */}
            <div className="bg-white rounded-xl p-4 border border-amber-100 shadow-sm space-y-3">
                <h4 className="font-bold text-base text-gray-900">
                    {vi ? "Mô tả thêm" : "Additional information"}
                </h4>
                <div className="space-y-1">
                    <Label htmlFor="link_google_map" className="text-xs font-semibold text-gray-700">
                        {vi ? "Link Google Map" : "Google Maps link"}
                    </Label>
                    <Input
                        id="link_google_map"
                        type="url"
                        maxLength={500}
                        pattern="https://.*"
                        title={vi ? "Link phải bắt đầu bằng https://" : "Link must start with https://"}
                        placeholder="https://maps.app.goo.gl/..."
                        value={value.linkGoogleMap ?? ""}
                        onChange={(e) => set("linkGoogleMap", toTextOrNull(e.target.value))}
                        className="h-9 text-sm"
                    />
                </div>
                <div className="space-y-1">
                    <Label htmlFor="tien_ich_xung_quanh" className="text-xs font-semibold text-gray-700">
                        {vi ? "Tiện ích xung quanh" : "Nearby facilities"}
                    </Label>
                    <Textarea
                        id="tien_ich_xung_quanh"
                        rows={3}
                        maxLength={2000}
                        placeholder={vi ? "Gần chợ, trường học, siêu thị..." : "Near market, school, supermarket..."}
                        value={value.tienIchXungQuanh ?? ""}
                        onChange={(e) => set("tienIchXungQuanh", toTextOrNull(e.target.value))}
                    />
                </div>
                <div className="space-y-1">
                    <Label htmlFor="ghi_chu_phong" className="text-xs font-semibold text-gray-700">
                        {vi ? "Ghi chú" : "Notes"}
                    </Label>
                    <Textarea
                        id="ghi_chu_phong"
                        rows={2}
                        maxLength={2000}
                        placeholder={vi ? "Cọc 1 tháng, hợp đồng tối thiểu 6 tháng..." : "1 month deposit, min. 6 month contract..."}
                        value={value.ghiChu ?? ""}
                        onChange={(e) => set("ghiChu", toTextOrNull(e.target.value))}
                    />
                </div>
            </div>
            <ConfirmDialog />
        </div>
    )
}
