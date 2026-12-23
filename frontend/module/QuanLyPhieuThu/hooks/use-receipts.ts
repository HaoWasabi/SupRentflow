"use client"

import { useCallback, useEffect, useMemo, useState } from 'react'
import { getAllActiveReceipts } from '@/module/QuanLyPhieuThu/api/receipt-api'
import { Receipt } from '../types/Receipt'

export interface ReceiptSummary {
    totalReceipts: number
    totalAmount: number
    monthlyRevenue: number
    pendingReceipts: number
}

export type ReceiptStatusFilter = "all" | "active" | "cancelled"

const ITEMS_PER_PAGE = 8

const isCancelled = (r: Receipt) => r.trangThai === "DA_XOA" || r.trangThai === "CANCELLED"

export function calculateSummary(receiptList: Receipt[]): ReceiptSummary {
    const now = new Date()
    const currentMonth = now.getMonth()
    const currentYear = now.getFullYear()

    const totalAmount = receiptList.reduce((sum, r) => sum + r.soTienThu, 0)
    const monthlyRevenue = receiptList
        .filter((r) => {
            const d = new Date(r.ngayThu)
            return d.getMonth() === currentMonth && d.getFullYear() === currentYear
        })
        .reduce((sum, r) => sum + r.soTienThu, 0)

    return {
        totalReceipts: receiptList.length,
        totalAmount,
        monthlyRevenue,
        pendingReceipts: receiptList.filter((r) => !isCancelled(r)).length,
    }
}

export function filterReceipts(
    receipts: Receipt[],
    searchTerm: string,
    filterStatus: ReceiptStatusFilter,
    startDate?: Date,
    endDate?: Date,
): Receipt[] {
    let filtered = receipts

    if (searchTerm) {
        const term = searchTerm.toLowerCase()
        filtered = filtered.filter((r) =>
            r.maPhieuThu.toString().includes(searchTerm) ||
            r.maHoaDon.toString().includes(searchTerm) ||
            r.maKhachThue.toString().includes(searchTerm) ||
            (r.ghiChu && r.ghiChu.toLowerCase().includes(term))
        )
    }

    if (startDate || endDate) {
        const endOfDay = endDate ? new Date(endDate) : undefined
        endOfDay?.setHours(23, 59, 59, 999)
        filtered = filtered.filter((r) => {
            const d = new Date(r.ngayThu)
            if (startDate && d < startDate) return false
            if (endOfDay && d > endOfDay) return false
            return true
        })
    }

    if (filterStatus === "active") filtered = filtered.filter((r) => !isCancelled(r))
    if (filterStatus === "cancelled") filtered = filtered.filter(isCancelled)

    return filtered
}

/** Chuyển lỗi kỹ thuật thành thông báo dễ hiểu cho người dùng. */
function friendlyError(error: unknown, language: string): string {
    const vi = language === "vi"
    const msg = error instanceof Error ? error.message : ""
    if (msg.includes("401") || msg.includes("Unauthorized")) {
        return vi ? "Phiên đăng nhập đã hết hạn. Vui lòng đăng nhập lại." : "Session expired. Please login again."
    }
    if (msg.includes("404")) return vi ? "Không tìm thấy dịch vụ phiếu thu" : "Receipt service not found"
    if (msg.includes("500")) return vi ? "Lỗi máy chủ nội bộ" : "Internal server error"
    if (msg.includes("Failed to fetch") || msg.includes("NetworkError")) {
        return vi ? "Không thể kết nối đến máy chủ" : "Unable to connect to server"
    }
    return vi ? "Lỗi khi tải danh sách phiếu thu" : "Error loading receipts"
}

/**
 * Dữ liệu và trạng thái của trang phiếu thu: tải, lọc, thống kê, phân trang.
 * Component giao diện chỉ cần hiển thị những gì hook trả về.
 */
export function useReceipts(language: string, showError: (message: string) => void) {
    const [receipts, setReceipts] = useState<Receipt[]>([])
    const [isLoading, setIsLoading] = useState(true)
    const [hasError, setHasError] = useState(false)
    const [searchTerm, setSearchTerm] = useState("")
    const [filterStatus, setFilterStatus] = useState<ReceiptStatusFilter>("all")
    const [startDate, setStartDate] = useState<Date | undefined>(undefined)
    const [endDate, setEndDate] = useState<Date | undefined>(undefined)
    const [currentPage, setCurrentPage] = useState(1)

    const loadReceipts = useCallback(async () => {
        setIsLoading(true)
        setHasError(false)
        try {
            const result = await getAllActiveReceipts()
            if (result.status === "success" && Array.isArray(result.data)) {
                setReceipts(result.data)
            } else {
                showError(result.message || (language === "vi" ? "Không thể tải danh sách phiếu thu" : "Failed to load receipts"))
                setReceipts([])
                setHasError(true)
            }
        } catch (error) {
            console.error("Network Error loading receipts:", error)
            showError(friendlyError(error, language))
            setReceipts([])
            setHasError(true)
        } finally {
            setIsLoading(false)
        }
    }, [language, showError])

    // Tải dữ liệu một lần khi vào trang
    useEffect(() => {
        void loadReceipts()
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [])

    const summary = useMemo(() => calculateSummary(receipts), [receipts])

    const filteredReceipts = useMemo(
        () => filterReceipts(receipts, searchTerm, filterStatus, startDate, endDate),
        [receipts, searchTerm, filterStatus, startDate, endDate]
    )

    // Về trang 1 khi bộ lọc hoặc dữ liệu thay đổi
    useEffect(() => {
        setCurrentPage(1)
    }, [receipts, searchTerm, filterStatus, startDate, endDate])

    const totalPages = Math.ceil(filteredReceipts.length / ITEMS_PER_PAGE)
    const startIndex = (currentPage - 1) * ITEMS_PER_PAGE
    const endIndex = startIndex + ITEMS_PER_PAGE
    const currentPageReceipts = filteredReceipts.slice(startIndex, endIndex)

    return {
        receipts,
        filteredReceipts,
        currentPageReceipts,
        summary,
        isLoading,
        hasError,
        loadReceipts,
        searchTerm, setSearchTerm,
        filterStatus, setFilterStatus,
        startDate, setStartDate,
        endDate, setEndDate,
        currentPage, setCurrentPage,
        totalPages, startIndex, endIndex,
    }
}
