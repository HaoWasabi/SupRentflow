import { API_ORIGIN } from "@/utils/api-config";
import { authenticatedFetch } from "@/utils/auth-api";
import type { DichVuRequest, DichVuResponse } from "../types/dich-vu-types";

const API_BASE_URL = API_ORIGIN;

export interface ApiResponse<T> {
    status: number | string;
    message: string;
    data: T;
}

async function request<T>(path: string, init?: RequestInit): Promise<ApiResponse<T>> {
    const response = await authenticatedFetch(`${API_BASE_URL}/api/service${path}`, init);
    const payload = await response.json();
    if (!response.ok) {
        throw new Error(payload.message || payload.data || `HTTP ${response.status}`);
    }
    return payload as ApiResponse<T>;
}

export function getDichVuApi(): Promise<ApiResponse<DichVuResponse[]>> {
    return request<DichVuResponse[]>("");
}

export function createDichVuApi(input: DichVuRequest): Promise<ApiResponse<DichVuResponse>> {
    return request<DichVuResponse>("", {
        method: "POST",
        body: JSON.stringify(input),
    });
}

export function updateDichVuApi(id: number, input: DichVuRequest): Promise<ApiResponse<DichVuResponse>> {
    return request<DichVuResponse>(`/${id}`, {
        method: "PUT",
        body: JSON.stringify(input),
    });
}

export function setDichVuStatusApi(id: number, active: boolean): Promise<ApiResponse<null>> {
    return active
        ? request<null>(`/${id}/activate`, { method: "POST" })
        : request<null>(`/${id}`, { method: "DELETE" });
}

export function deleteDichVuApi(id: number): Promise<ApiResponse<null>> {
    return request<null>(`/${id}/permanent`, { method: "DELETE" });
}
