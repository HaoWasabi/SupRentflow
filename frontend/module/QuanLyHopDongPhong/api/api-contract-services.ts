import { API_ORIGIN } from "@/utils/api-config";
import { authenticatedFetch } from "@/utils/auth-api";
import type { ContractService, ContractServiceRequest } from "@/module/QuanLyDichVuPhong/types/dich-vu-types";

export async function getContractServices(contractId: number): Promise<ContractService[]> {
    const response = await authenticatedFetch(`${API_ORIGIN}/api/hop-dong-phong/${contractId}/services`);
    const payload = await response.json();
    if (!response.ok) {
        throw new Error(payload.message || payload.data || `HTTP ${response.status}`);
    }
    return payload.data as ContractService[];
}

export function contractServiceRequest(service: ContractService): ContractServiceRequest {
    return {
        maDichVu: service.maDichVu,
        donGiaThoaThuan: Number(service.donGiaThoaThuan),
        soLuongMacDinh: service.soLuongMacDinh == null ? undefined : Number(service.soLuongMacDinh),
    };
}
