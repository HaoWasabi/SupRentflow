"use client"

import { useCallback, useEffect, useMemo, useState } from "react"
import { currentManagerRoomApi } from "@/module/QuanLyPhong/api/api-quan-ly-phong"
import type { RoomResponse } from "@/module/QuanLyPhong/types/room-types"
import { getAllActiveContracts } from "@/module/QuanLyHopDongPhong/api/api-quan-ly-hop-dong"
import type { Contract } from "@/module/QuanLyHopDongPhong/types/contract"
import { getAllActiveInvoices } from "@/module/QuanLyHoaDon/api/api-quan-ly-hoa-don"
import type { Invoice } from "@/module/QuanLyHoaDon/types/invoice"
import { getAllActiveReceipts } from "@/module/QuanLyPhieuThu/api/receipt-api"
import type { Receipt } from "@/module/QuanLyPhieuThu/types/Receipt"
import { fetchTenantsForCurrentManager } from "@/module/QuanLyKhachThue/api/api-tenant"

export interface MonthPoint {
    /** Khóa dạng YYYY-MM */
    key: string
    month: number
    year: number
    billed: number
    collected: number
}

export interface DashboardData {
    rooms: RoomResponse[]
    contracts: Contract[]
    invoices: Invoice[]
    receipts: Receipt[]
    activeTenantCount: number | null
}

const MONTHS = 6
const EXPIRY_WINDOW_DAYS = 30

const num = (v: unknown) => {
    const n = typeof v === "string" ? parseFloat(v) : typeof v === "number" ? v : 0
    return Number.isFinite(n) ? n : 0
}

const monthKey = (y: number, m: number) => `${y}-${String(m).padStart(2, "0")}`

/** 6 tháng gần nhất, tháng cũ nhất đứng đầu. */
function lastMonths(count: number, now = new Date()) {
    const out: { key: string; month: number; year: number }[] = []
    for (let i = count - 1; i >= 0; i--) {
        const d = new Date(now.getFullYear(), now.getMonth() - i, 1)
        out.push({ key: monthKey(d.getFullYear(), d.getMonth() + 1), month: d.getMonth() + 1, year: d.getFullYear() })
    }
    return out
}

const isDeletedReceipt = (r: Receipt) => r.trangThai === "DA_XOA" || r.trangThai === "CANCELLED"

export function computeDashboard(data: DashboardData, now = new Date()) {
    const rooms = data.rooms.filter((r) => r.trangThai !== "daXoa")
    const roomStatus = {
        rented: rooms.filter((r) => r.trangThai === "hoatDong").length,
        vacant: rooms.filter((r) => r.trangThai === "phongTrong").length,
        maintenance: rooms.filter((r) => r.trangThai === "baoTri").length,
    }
    const occupancyRate = rooms.length ? roomStatus.rented / rooms.length : 0

    const contracts = data.contracts.filter((c) => c.trangThai !== "daXoa")

    const invoices = data.invoices.filter((i) => i.trangThai !== "DA_XOA")
    const unpaid = invoices.filter((i) => i.trangThai === "CON_NO")
    const invoiceStatus = {
        paid: invoices.filter((i) => i.trangThai === "DA_THANH_TOAN").length,
        unpaid: unpaid.length,
    }
    const totalDebt = unpaid.reduce((s, i) => s + num(i.tienConNo), 0)

    const receipts = data.receipts.filter((r) => !isDeletedReceipt(r))

    // Doanh thu theo tháng: tiền phát hành (hóa đơn theo kỳ) và tiền đã thu (phiếu thu theo ngày thu)
    const months: MonthPoint[] = lastMonths(MONTHS, now).map((m) => ({ ...m, billed: 0, collected: 0 }))
    const byKey = new Map(months.map((m) => [m.key, m]))
    for (const inv of invoices) {
        const p = byKey.get(monthKey(inv.nam, inv.thang))
        if (p) p.billed += num(inv.tongTien)
    }
    for (const r of receipts) {
        const d = new Date(r.ngayThu)
        if (Number.isNaN(d.getTime())) continue
        const p = byKey.get(monthKey(d.getFullYear(), d.getMonth() + 1))
        if (p) p.collected += num(r.soTienThu)
    }
    const thisMonth = months[months.length - 1]
    const lastMonth = months[months.length - 2]
    const revenueChange = lastMonth && lastMonth.collected > 0
        ? (thisMonth.collected - lastMonth.collected) / lastMonth.collected
        : null
    const collectionRate = thisMonth.billed > 0 ? thisMonth.collected / thisMonth.billed : null

    // Hợp đồng sắp hết hạn trong 30 ngày tới
    const today = new Date(now.getFullYear(), now.getMonth(), now.getDate())
    const limit = new Date(today)
    limit.setDate(limit.getDate() + EXPIRY_WINDOW_DAYS)
    const expiringContracts = contracts
        .map((c) => ({ contract: c, end: c.ngayKetThuc ? new Date(c.ngayKetThuc) : null }))
        .filter((x): x is { contract: Contract; end: Date } =>
            !!x.end && !Number.isNaN(x.end.getTime()) && x.end >= today && x.end <= limit)
        .sort((a, b) => a.end.getTime() - b.end.getTime())
        .map((x) => ({
            ...x,
            daysLeft: Math.round((x.end.getTime() - today.getTime()) / 86_400_000),
        }))

    const topDebts = [...unpaid]
        .sort((a, b) => num(b.tienConNo) - num(a.tienConNo))
        .slice(0, 5)

    return {
        totalRooms: rooms.length,
        roomStatus,
        occupancyRate,
        activeContracts: contracts.length,
        activeTenantCount: data.activeTenantCount,
        invoiceStatus,
        totalDebt,
        months,
        thisMonth,
        revenueChange,
        collectionRate,
        expiringContracts,
        topDebts,
    }
}

export type DashboardStats = ReturnType<typeof computeDashboard>

/** Nguồn dữ liệu Dashboard người dùng được phép đọc. */
export interface DashboardAccess {
    rooms: boolean
    contracts: boolean
    invoices: boolean
    receipts: boolean
    tenants: boolean
}

/**
 * Tải song song dữ liệu cho Dashboard. Một nguồn lỗi không làm hỏng cả trang.
 * Chỉ gọi API của nguồn được phép (`access`); `access = null` khi chưa tải xong quyền thì chưa gọi gì.
 */
export function useDashboardData(access: DashboardAccess | null) {
    const [data, setData] = useState<DashboardData | null>(null)
    const [loading, setLoading] = useState(true)
    const [failedSources, setFailedSources] = useState<string[]>([])
    const key = access ? JSON.stringify(access) : null

    const load = useCallback(async () => {
        if (!key) return
        const can: DashboardAccess = JSON.parse(key)
        setLoading(true)
        const skip = Promise.resolve(undefined)
        const [rooms, contracts, invoices, receipts, tenants] = await Promise.allSettled([
            can.rooms ? currentManagerRoomApi.getAllRoomsActive() : skip,
            can.contracts ? getAllActiveContracts() : skip,
            can.invoices ? getAllActiveInvoices() : skip,
            can.receipts ? getAllActiveReceipts() : skip,
            can.tenants ? fetchTenantsForCurrentManager(0, "", "hoatDong") : skip,
        ])

        const failed: string[] = []
        const pick = <T,>(r: PromiseSettledResult<{ data?: T | null } | undefined>, name: keyof DashboardAccess): T | null => {
            if (!can[name]) return null
            if (r.status === "fulfilled" && r.value?.data != null) return r.value.data as T
            failed.push(name)
            return null
        }

        const tenantPage = pick<{ totalElements?: number }>(tenants, "tenants")
        setData({
            rooms: pick<RoomResponse[]>(rooms, "rooms") ?? [],
            contracts: pick<Contract[]>(contracts, "contracts") ?? [],
            invoices: pick<Invoice[]>(invoices, "invoices") ?? [],
            receipts: pick<Receipt[]>(receipts, "receipts") ?? [],
            activeTenantCount: tenantPage?.totalElements ?? null,
        })
        setFailedSources(failed)
        setLoading(false)
    }, [key])

    useEffect(() => {
        void load()
    }, [load])

    const stats = useMemo(() => (data ? computeDashboard(data) : null), [data])

    return { stats, loading, failedSources, reload: load }
}
