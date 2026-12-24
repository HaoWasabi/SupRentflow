"use client"

import { useEffect, useState } from "react"
import { Check, MapPin, X } from "lucide-react"
import { useLanguageStore } from "@/zustand/language-tranlator"
import { amenityApi } from "../api/api-quan-ly-phong"
import type { Amenity, Room } from "../types/room-types"
import {
    floorLabel,
    gateLockLabel,
    safeHttpsUrl,
    sharingLabel,
    yesNoLabel,
} from "../utils/room-detail-labels"

interface RoomDetailsViewProps {
    room: Room
}

/** Phần "Thông tin chi tiết" + "Tiện nghi" + "Mô tả thêm" trong dialog xem phòng. */
export default function RoomDetailsView({ room }: RoomDetailsViewProps) {
    const { language } = useLanguageStore()
    const vi = language === "vi"
    const d = room.details
    const [catalog, setCatalog] = useState<Amenity[] | null>(null)

    // Cần danh mục để hiện cả tiện nghi phòng KHÔNG có (dấu ✗) như bảng tin phòng trọ.
    useEffect(() => {
        let active = true
        amenityApi
            .list()
            .then((items) => {
                if (active) setCatalog(items)
            })
            .catch(() => {
                if (active) setCatalog([])
            })
        return () => {
            active = false
        }
    }, [])

    const area = room.width && room.height ? `${(room.width * room.height).toFixed(1)} m²` : ""
    const money = (v: number | null) => (v == null ? "" : `${new Intl.NumberFormat("vi-VN").format(v)} VND`)
    const empty = vi ? "—" : "—"

    const rows: { label: string; value: string }[] = [
        { label: vi ? "Vị trí" : "Floor", value: floorLabel(d.viTriTang, language) },
        { label: vi ? "Diện tích" : "Area", value: area },
        { label: vi ? "SL người tối đa" : "Max people", value: room.maxTenants ? String(room.maxTenants) : "" },
        { label: vi ? "SL xe" : "Vehicles", value: d.soLuongXe == null ? "" : String(d.soLuongXe) },
        { label: "Toilet", value: sharingLabel(d.toilet, language) },
        { label: vi ? "Để xe" : "Parking", value: sharingLabel(d.deXe, language) },
        { label: vi ? "Sân phơi" : "Drying area", value: sharingLabel(d.sanPhoi, language) },
        { label: vi ? "Khóa cổng" : "Gate lock", value: gateLockLabel(d.khoaCong, language) },
        { label: vi ? "Giờ giấc" : "Curfew", value: d.gioGiac ?? "" },
        { label: vi ? "Nuôi thú cưng" : "Pets", value: yesNoLabel(d.nuoiThuCung, language) },
        { label: vi ? "Nhận xe điện" : "E-bikes", value: yesNoLabel(d.nhanXeDien, language) },
        { label: vi ? "Chung chủ" : "Live-in landlord", value: yesNoLabel(d.chungChu, language) },
        { label: vi ? "Cọc giữ chỗ" : "Holding deposit", value: money(d.cocGiuCho) },
        {
            label: vi ? "Hẹn dọn vào" : "Move-in within",
            value: d.henDonVaoNgay == null ? "" : `${d.henDonVaoNgay} ${vi ? "ngày" : "days"}`,
        },
    ]

    const ownedIds = new Set(room.amenities.map((a) => a.maTienNghi))
    // Danh mục chưa tải được thì vẫn hiện tiện nghi phòng đang có.
    const amenityList = catalog && catalog.length > 0
        ? catalog.map((a) => ({ id: a.maTienNghi, name: a.tenTienNghi, has: ownedIds.has(a.maTienNghi) }))
        : room.amenities.map((a) => ({ id: a.maTienNghi, name: a.tenTienNghi, has: true }))
    const mapUrl = safeHttpsUrl(d.linkGoogleMap)

    return (
        <div className="space-y-6">
            <div className="bg-white rounded-xl p-6 border border-sky-100 shadow-sm">
                <h4 className="font-bold text-lg text-gray-900 mb-4">
                    {vi ? "Thông tin chi tiết" : "Room details"}
                </h4>
                <dl className="grid grid-cols-2 md:grid-cols-3 gap-x-6 gap-y-2 text-sm">
                    {rows.map((row) => (
                        <div key={row.label} className="flex gap-1 min-w-0">
                            <dt className="text-gray-500 shrink-0">{row.label}:</dt>
                            <dd className="font-semibold text-gray-900 truncate">{row.value || empty}</dd>
                        </div>
                    ))}
                </dl>
            </div>

            <div className="bg-white rounded-xl p-6 border border-emerald-100 shadow-sm">
                <h4 className="font-bold text-lg text-gray-900 mb-4">{vi ? "Tiện nghi" : "Amenities"}</h4>
                {catalog === null ? (
                    <p className="text-sm text-gray-500">{vi ? "Đang tải..." : "Loading..."}</p>
                ) : amenityList.length === 0 ? (
                    <p className="text-sm text-gray-500">{vi ? "Chưa có tiện nghi nào." : "No amenities."}</p>
                ) : (
                    <ul className="grid grid-cols-2 md:grid-cols-3 gap-x-6 gap-y-1.5 text-sm">
                        {amenityList.map((a) => (
                            <li key={a.id} className="flex items-center gap-1.5">
                                <span className="text-gray-700">{a.name}:</span>
                                {a.has ? (
                                    <Check className="h-4 w-4 text-blue-600" aria-label={vi ? "Có" : "Yes"} />
                                ) : (
                                    <X className="h-4 w-4 text-red-500" aria-label={vi ? "Không" : "No"} />
                                )}
                            </li>
                        ))}
                    </ul>
                )}
            </div>

            {(mapUrl || d.tienIchXungQuanh || d.ghiChu) && (
                <div className="bg-white rounded-xl p-6 border border-amber-100 shadow-sm space-y-3 text-sm">
                    <h4 className="font-bold text-lg text-gray-900">{vi ? "Mô tả thêm" : "Additional information"}</h4>
                    {mapUrl && (
                        <a
                            href={mapUrl}
                            target="_blank"
                            rel="noopener noreferrer"
                            className="inline-flex items-center gap-1 font-medium text-green-700 hover:underline"
                        >
                            <MapPin className="h-4 w-4" />
                            {vi ? "Xem trên Google Map" : "Open in Google Maps"}
                        </a>
                    )}
                    {d.tienIchXungQuanh && (
                        <div>
                            <p className="font-semibold text-red-600 underline">{vi ? "Tiện ích xung quanh:" : "Nearby:"}</p>
                            <p className="whitespace-pre-wrap break-words text-gray-800">{d.tienIchXungQuanh}</p>
                        </div>
                    )}
                    {d.ghiChu && (
                        <div>
                            <p className="font-semibold text-gray-700">{vi ? "Ghi chú:" : "Notes:"}</p>
                            <p className="whitespace-pre-wrap break-words font-medium text-gray-900">{d.ghiChu}</p>
                        </div>
                    )}
                </div>
            )}
        </div>
    )
}
