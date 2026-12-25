"use client"

import Link from "next/link"
import { useLanguageStore } from "@/zustand/language-tranlator"
import {
    AlertTriangle, ArrowRight, CalendarClock, DollarSign, FileText, Home,
    RotateCw, ShieldOff, TrendingDown, TrendingUp, Users, Wallet,
} from "lucide-react"
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card"
import { Button } from "@/components/ui/button"
import { Skeleton } from "@/components/ui/skeleton"
import { EmptyState } from "@/components/states"
import { cn } from "@/lib/utils"
import { useMemo } from "react"
import { usePermissionStore } from "@/zustand/permission-store"
import { useDashboardData, type DashboardAccess, type DashboardStats } from "../hooks/use-dashboard-data"
import { DonutChart, GroupedBarChart, formatVnd } from "./charts"

const MONTH_VI = ["Th1", "Th2", "Th3", "Th4", "Th5", "Th6", "Th7", "Th8", "Th9", "Th10", "Th11", "Th12"]
const MONTH_EN = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]

const pct = (v: number) => `${Math.round(v * 100)}%`

interface StatCardProps {
    title: string
    value: string
    hint?: React.ReactNode
    icon: React.ElementType
    iconClass: string
    href?: string
}

function StatCard({ title, value, hint, icon: Icon, iconClass, href }: StatCardProps) {
    const body = (
        <Card className="h-full transition-shadow hover:shadow-md">
            <CardContent className="flex items-start justify-between gap-3 p-5">
                <div className="min-w-0">
                    <p className="text-sm font-medium text-gray-600">{title}</p>
                    <p className="mt-1 truncate text-2xl font-bold text-gray-900" title={value}>{value}</p>
                    {hint && <div className="mt-1 text-xs text-gray-600">{hint}</div>}
                </div>
                <div className={cn("shrink-0 rounded-xl p-2.5", iconClass)}>
                    <Icon className="h-5 w-5" aria-hidden="true" />
                </div>
            </CardContent>
        </Card>
    )
    return href ? (
        <Link href={href} className="block rounded-xl focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-blue-600">
            {body}
        </Link>
    ) : body
}

function Trend({ change, language }: { change: number | null; language: string }) {
    if (change === null) {
        return <span>{language === "vi" ? "Chưa có dữ liệu tháng trước" : "No data for last month"}</span>
    }
    const up = change >= 0
    const Icon = up ? TrendingUp : TrendingDown
    return (
        <span className={cn("inline-flex items-center gap-1 font-medium", up ? "text-green-700" : "text-red-700")}>
            <Icon className="h-3 w-3" aria-hidden="true" />
            {up ? "+" : ""}{pct(change)} {language === "vi" ? "so với tháng trước" : "vs last month"}
        </span>
    )
}

function DashboardSkeleton() {
    return (
        <div className="space-y-5" role="status" aria-live="polite">
            <span className="sr-only">Đang tải / Loading...</span>
            <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 xl:grid-cols-5">
                {Array.from({ length: 5 }).map((_, i) => <Skeleton key={i} className="h-28 rounded-xl" />)}
            </div>
            <div className="grid grid-cols-1 gap-4 xl:grid-cols-3">
                <Skeleton className="h-80 rounded-xl xl:col-span-2" />
                <Skeleton className="h-80 rounded-xl" />
            </div>
        </div>
    )
}

function DashboardContent({ stats, language, access }: { stats: DashboardStats; language: string; access: DashboardAccess }) {
    const vi = language === "vi"
    const monthNames = vi ? MONTH_VI : MONTH_EN
    const categories = stats.months.map((m) => monthNames[m.month - 1])
    // Chỉ hiện phần có quyền đọc dữ liệu tương ứng.
    const revenueSeries = [
        access.invoices && { key: "billed", label: vi ? "Phát hành (hóa đơn)" : "Billed (invoices)", fillClass: "fill-indigo-300", swatchClass: "bg-indigo-300", values: stats.months.map((m) => m.billed) },
        access.receipts && { key: "collected", label: vi ? "Đã thu (phiếu thu)" : "Collected (receipts)", fillClass: "fill-emerald-500", swatchClass: "bg-emerald-500", values: stats.months.map((m) => m.collected) },
    ].filter((s): s is { key: string; label: string; fillClass: string; swatchClass: string; values: number[] } => !!s)

    return (
        <>
            {/* Chỉ số chính */}
            <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 xl:grid-cols-5">
                {access.rooms && <StatCard
                    title={vi ? "Tỷ lệ lấp đầy" : "Occupancy"}
                    value={pct(stats.occupancyRate)}
                    hint={vi
                        ? `${stats.roomStatus.rented}/${stats.totalRooms} phòng đã thuê`
                        : `${stats.roomStatus.rented}/${stats.totalRooms} rooms rented`}
                    icon={Home}
                    iconClass="bg-indigo-50 text-indigo-600"
                    href="/rooms"
                />}
                {access.tenants && <StatCard
                    title={vi ? "Khách đang thuê" : "Active tenants"}
                    value={stats.activeTenantCount === null ? "—" : String(stats.activeTenantCount)}
                    hint={vi ? "Khách ở trạng thái hoạt động" : "Tenants with active status"}
                    icon={Users}
                    iconClass="bg-sky-50 text-sky-600"
                    href="/tenants"
                />}
                {access.contracts && <StatCard
                    title={vi ? "Hợp đồng hiệu lực" : "Active contracts"}
                    value={String(stats.activeContracts)}
                    hint={stats.expiringContracts.length > 0
                        ? <span className="font-medium text-amber-700">
                            {vi
                                ? `${stats.expiringContracts.length} sắp hết hạn trong 30 ngày`
                                : `${stats.expiringContracts.length} expiring within 30 days`}
                          </span>
                        : (vi ? "Không có hợp đồng sắp hết hạn" : "None expiring soon")}
                    icon={FileText}
                    iconClass="bg-violet-50 text-violet-600"
                    href="/contracts"
                />}
                {access.receipts && <StatCard
                    title={vi ? "Đã thu tháng này" : "Collected this month"}
                    value={formatVnd(stats.thisMonth.collected)}
                    hint={<Trend change={stats.revenueChange} language={language} />}
                    icon={DollarSign}
                    iconClass="bg-emerald-50 text-emerald-600"
                    href="/receipt"
                />}
                {access.invoices && <StatCard
                    title={vi ? "Công nợ chưa thu" : "Outstanding debt"}
                    value={formatVnd(stats.totalDebt)}
                    hint={vi
                        ? `${stats.invoiceStatus.unpaid} hóa đơn còn nợ`
                        : `${stats.invoiceStatus.unpaid} unpaid invoices`}
                    icon={Wallet}
                    iconClass={stats.totalDebt > 0 ? "bg-red-50 text-red-600" : "bg-gray-100 text-gray-600"}
                    href="/invoices"
                />}
            </div>

            {/* Doanh thu (cả hàng) + tình trạng phòng / hóa đơn (hàng dưới) */}
            <div className="grid grid-cols-1 gap-4">
                {revenueSeries.length > 0 && <Card className="min-w-0">
                    <CardHeader className="pb-2">
                        <CardTitle className="text-base">
                            {vi ? "Doanh thu 6 tháng gần nhất" : "Revenue, last 6 months"}
                        </CardTitle>
                        {access.invoices && access.receipts && <p className="text-sm text-gray-600">
                            {stats.collectionRate === null
                                ? (vi ? "Tháng này chưa phát hành hóa đơn." : "No invoices issued this month yet.")
                                : (vi
                                    ? `Tỷ lệ thu tháng này: ${pct(stats.collectionRate)} số tiền đã phát hành`
                                    : `Collection rate this month: ${pct(stats.collectionRate)} of billed amount`)}
                        </p>}
                    </CardHeader>
                    <CardContent>
                        <GroupedBarChart
                            title={vi ? "Biểu đồ doanh thu theo tháng" : "Monthly revenue chart"}
                            categories={categories}
                            language={language}
                            series={revenueSeries.map((s) => ({ key: s.key, label: s.label, fillClass: s.fillClass, swatchClass: s.swatchClass }))}
                            values={revenueSeries.map((s) => s.values)}
                        />
                    </CardContent>
                </Card>}

                <div className="grid min-w-0 grid-cols-1 gap-4 md:grid-cols-2">
                    {access.rooms && <Card>
                        <CardHeader className="pb-2">
                            <CardTitle className="text-base">{vi ? "Tình trạng phòng" : "Room status"}</CardTitle>
                        </CardHeader>
                        <CardContent>
                            <DonutChart
                                title={vi ? "Biểu đồ tình trạng phòng" : "Room status chart"}
                                centerValue={String(stats.totalRooms)}
                                centerLabel={vi ? "phòng" : "rooms"}
                                emptyText={vi ? "Chưa có phòng nào." : "No rooms yet."}
                                slices={[
                                    { label: vi ? "Đã thuê" : "Rented", value: stats.roomStatus.rented, strokeClass: "stroke-indigo-500", swatchClass: "bg-indigo-500" },
                                    { label: vi ? "Phòng trống" : "Vacant", value: stats.roomStatus.vacant, strokeClass: "stroke-emerald-500", swatchClass: "bg-emerald-500" },
                                    { label: vi ? "Bảo trì" : "Maintenance", value: stats.roomStatus.maintenance, strokeClass: "stroke-amber-500", swatchClass: "bg-amber-500" },
                                ]}
                            />
                        </CardContent>
                    </Card>}
                    {access.invoices && <Card>
                        <CardHeader className="pb-2">
                            <CardTitle className="text-base">{vi ? "Thanh toán hóa đơn" : "Invoice payments"}</CardTitle>
                        </CardHeader>
                        <CardContent>
                            <DonutChart
                                title={vi ? "Biểu đồ thanh toán hóa đơn" : "Invoice payment chart"}
                                centerValue={String(stats.invoiceStatus.paid + stats.invoiceStatus.unpaid)}
                                centerLabel={vi ? "hóa đơn" : "invoices"}
                                emptyText={vi ? "Chưa có hóa đơn nào." : "No invoices yet."}
                                slices={[
                                    { label: vi ? "Đã thanh toán" : "Paid", value: stats.invoiceStatus.paid, strokeClass: "stroke-emerald-500", swatchClass: "bg-emerald-500" },
                                    { label: vi ? "Còn nợ" : "Unpaid", value: stats.invoiceStatus.unpaid, strokeClass: "stroke-red-500", swatchClass: "bg-red-500" },
                                ]}
                            />
                        </CardContent>
                    </Card>}
                </div>
            </div>

            {/* Việc cần xử lý */}
            <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
                {access.contracts && <Card className="min-w-0">
                    <CardHeader className="flex flex-row items-center justify-between gap-2 pb-2">
                        <CardTitle className="flex items-center gap-2 text-base">
                            <CalendarClock className="h-4 w-4 text-amber-600" aria-hidden="true" />
                            {vi ? "Hợp đồng sắp hết hạn (30 ngày)" : "Contracts expiring (30 days)"}
                        </CardTitle>
                        <Link href="/contracts" className="inline-flex items-center gap-1 text-sm font-medium text-blue-700 hover:underline">
                            {vi ? "Xem tất cả" : "View all"} <ArrowRight className="h-3 w-3" aria-hidden="true" />
                        </Link>
                    </CardHeader>
                    <CardContent>
                        {stats.expiringContracts.length === 0 ? (
                            <EmptyState
                                className="py-6"
                                icon={CalendarClock}
                                title={vi ? "Không có hợp đồng sắp hết hạn" : "No contracts expiring soon"}
                            />
                        ) : (
                            <ul className="divide-y">
                                {stats.expiringContracts.slice(0, 5).map(({ contract, end, daysLeft }) => (
                                    <li key={String(contract.maHopDongPhong)} className="flex items-center justify-between gap-3 py-2.5">
                                        <div className="min-w-0">
                                            <p className="truncate font-medium text-gray-900">
                                                {contract.tenPhong ?? `${vi ? "Phòng" : "Room"} #${contract.maPhong ?? "?"}`}
                                                {contract.tenKhachThue && <span className="font-normal text-gray-600"> · {contract.tenKhachThue}</span>}
                                            </p>
                                            <p className="text-xs text-gray-600">
                                                {vi ? "Hết hạn" : "Ends"} {end.toLocaleDateString(vi ? "vi-VN" : "en-US")}
                                            </p>
                                        </div>
                                        <span className={cn(
                                            "shrink-0 whitespace-nowrap rounded-full px-2.5 py-0.5 text-xs font-semibold",
                                            daysLeft <= 7 ? "bg-red-50 text-red-700" : "bg-amber-50 text-amber-800"
                                        )}>
                                            {daysLeft === 0
                                                ? (vi ? "Hôm nay" : "Today")
                                                : (vi ? `Còn ${daysLeft} ngày` : `${daysLeft} days left`)}
                                        </span>
                                    </li>
                                ))}
                            </ul>
                        )}
                    </CardContent>
                </Card>}

                {access.invoices && <Card className="min-w-0">
                    <CardHeader className="flex flex-row items-center justify-between gap-2 pb-2">
                        <CardTitle className="flex items-center gap-2 text-base">
                            <AlertTriangle className="h-4 w-4 text-red-600" aria-hidden="true" />
                            {vi ? "Hóa đơn nợ nhiều nhất" : "Largest unpaid invoices"}
                        </CardTitle>
                        <Link href="/invoices" className="inline-flex items-center gap-1 text-sm font-medium text-blue-700 hover:underline">
                            {vi ? "Xem tất cả" : "View all"} <ArrowRight className="h-3 w-3" aria-hidden="true" />
                        </Link>
                    </CardHeader>
                    <CardContent>
                        {stats.topDebts.length === 0 ? (
                            <EmptyState
                                className="py-6"
                                icon={Wallet}
                                title={vi ? "Không có hóa đơn còn nợ" : "No unpaid invoices"}
                            />
                        ) : (
                            <ul className="divide-y">
                                {stats.topDebts.map((inv) => (
                                    <li key={inv.maHoaDon} className="flex items-center justify-between gap-3 py-2.5">
                                        <div className="min-w-0">
                                            <p className="truncate font-medium text-gray-900">
                                                {inv.tenPhong ?? `${vi ? "Hóa đơn" : "Invoice"} #${inv.maHoaDon}`}
                                                {inv.tenKhachThue && <span className="font-normal text-gray-600"> · {inv.tenKhachThue}</span>}
                                            </p>
                                            <p className="text-xs text-gray-600">
                                                {vi ? `Kỳ ${inv.thang}/${inv.nam}` : `Period ${inv.thang}/${inv.nam}`}
                                            </p>
                                        </div>
                                        <span className="shrink-0 whitespace-nowrap font-semibold text-red-700">
                                            {formatVnd(Number(inv.tienConNo) || 0)}
                                        </span>
                                    </li>
                                ))}
                            </ul>
                        )}
                    </CardContent>
                </Card>}
            </div>
        </>
    )
}

function useDashboardAccess(): DashboardAccess | null {
    const me = usePermissionStore((s) => s.me)
    const loaded = usePermissionStore((s) => s.loaded)
    return useMemo(() => {
        if (!me) return loaded ? { rooms: false, contracts: false, invoices: false, receipts: false, tenants: false } : null
        const has = (p: string) => me.role.isOwner || me.permissions.includes(p)
        return {
            rooms: has("rooms.read"),
            contracts: has("contracts.read"),
            invoices: has("invoices.read"),
            receipts: has("receipts.read"),
            tenants: has("tenants.read"),
        }
    }, [me, loaded])
}

export default function DashboardManagementLayout() {
    const { language } = useLanguageStore()
    const vi = language === "vi"
    const access = useDashboardAccess()
    const { stats, loading, failedSources, reload } = useDashboardData(access)
    const nothing = !!access && !Object.values(access).some(Boolean)

    return (
        <div className="pt-8 pb-8 px-4 lg:px-6 min-w-0 flex flex-col gap-5">
            <div className="flex flex-wrap items-end justify-between gap-3">
                <div>
                    <h1 className="text-2xl font-bold text-gray-900">Dashboard</h1>
                    <p className="text-gray-600">
                        {vi ? "Tổng quan tình hình nhà trọ của bạn." : "An overview of your properties."}
                    </p>
                </div>
                <Button variant="outline" size="sm" onClick={() => void reload()} disabled={loading || nothing}>
                    <RotateCw className={cn("h-4 w-4", loading && "animate-spin")} aria-hidden="true" />
                    {vi ? "Làm mới" : "Refresh"}
                </Button>
            </div>

            {failedSources.length > 0 && !loading && (
                <div role="alert" className="flex items-start gap-2 rounded-lg border border-amber-200 bg-amber-50 p-3 text-sm text-amber-900">
                    <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />
                    {vi
                        ? "Một phần dữ liệu không tải được, số liệu có thể chưa đầy đủ."
                        : "Some data could not be loaded; figures may be incomplete."}
                </div>
            )}

            {nothing ? (
                <EmptyState
                    className="py-16"
                    icon={ShieldOff}
                    title={vi ? "Vai trò của bạn chưa được cấp quyền xem số liệu" : "Your role cannot view any statistics"}
                    description={vi ? "Dùng menu bên trái để vào các chức năng được phép." : "Use the menu to open the features you can access."}
                />
            ) : (!access || (loading && !stats)) ? <DashboardSkeleton /> : stats && access && (
                <DashboardContent stats={stats} language={language} access={access} />
            )}
        </div>
    )
}
