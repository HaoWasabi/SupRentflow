import type { ServiceBillingKind } from "./dich-vu-types";

export interface UtilityUsage {
    id: number;
    maPhong: number;
    tenPhong: string;
    thangNam: string; // Format: "YYYY-MM-DD"
    chiSoDienCu: number;
    chiSoDienMoi: number;
    chiSoNuocCu: number;
    chiSoNuocMoi: number;
    trangThai: 'hoatDong' | 'daXoa';
}

export interface UtilityUsageRequest {
    maPhong: number;
    thangNam: string; // Format: "YYYY-MM-DD"
    chiSoDienCu: number;
    chiSoDienMoi: number;
    chiSoNuocCu: number;
    chiSoNuocMoi: number;
    trangThai: 'hoatDong' | 'daXoa';
    chiTietDichVu?: UtilityUsageDetail[];
}

export interface UtilityUsageDetail {
    maDichVu: number;
    tenDichVu?: string;
    donViTinh?: string;
    kieuTinh?: ServiceBillingKind;
    soLuong?: number;
    chiSoCu?: number;
    chiSoMoi?: number;
    heSo?: number;
}

export interface UtilityUsageResponse {
    id: number;
    maPhong: number;
    tenPhong: string;
    thangNam: string;
    chiSoDienCu: number;
    chiSoDienMoi: number;
    chiSoNuocCu: number;
    chiSoNuocMoi: number;
    trangThai: 'hoatDong' | 'daXoa';
    chiTietDichVu?: UtilityUsageDetail[];
}

export interface ApiResponseV2<T = unknown> {
    message: string;
    data: T;
}
