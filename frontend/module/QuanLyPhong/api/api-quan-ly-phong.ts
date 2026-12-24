import { API_ORIGIN } from "@/utils/api-config";
import { authenticatedFetch, getAuthHeaders, getAuthToken } from '@/utils/auth-api';
import type {
  Amenity,
  RoomDetailFilters,
  RoomDetails,
  RoomImage,
  RoomResponse,
} from '../types/room-types';

// Get current manager ID from user session for SAAS support
export const getCurrentManagerId = (): number | null => {
    if (typeof window !== 'undefined') {
        const userStr = sessionStorage.getItem('user') || localStorage.getItem('user');
        
        if (userStr) {
            try {
                const user = JSON.parse(userStr);
                const managerId = user.maTaiKhoan || user.id || null;
                return managerId;
            } catch (error) {
                console.warn('Failed to parse user data:', error);
                return null;
            }
        }
    }
    return null;
};

const API_BASE_URL = `${API_ORIGIN}/api/rooms`;

// Kiểu response dùng chung với types/room-types.ts
export type { RoomResponse } from '../types/room-types';

export interface PagedResponse<T> {
  content: T[];
  page: number;
  size: number;
  totalPages: number;
  totalElements: number;
  first: boolean;
  last: boolean;
  hasNext: boolean;
  hasPrevious: boolean;
}

export interface ApiResponse<T> {
  message: string;
  data: T;
}

export interface RoomRequest {
  tenPhong: string;
  loaiPhong: string;
  diaChi: string;
  chieuDai: number;
  chieuRong: number;
  vatDung: string;
  giaThueCoBan: number;
  soLuongKhachToiDa: number;
  trangThai: string // Use union type for better type safety
  maQuanLy: number;
  /** Không gửi thì backend giữ nguyên chi tiết đang có */
  chiTiet?: RoomDetails;
  /** Không gửi thì backend giữ nguyên; [] để bỏ hết tiện nghi */
  maTienNghis?: number[];
}

// Đọc thông báo lỗi từ body `{ message, data }` của backend.
async function readErrorMessage(response: Response, fallback: string): Promise<string> {
    try {
        const body = await response.json();
        const message = typeof body?.message === 'string' ? body.message : '';
        const data = typeof body?.data === 'string' ? body.data : '';
        return message && message !== 'error' ? message : (data || fallback);
    } catch {
        return `${fallback}: ${response.status} ${response.statusText}`;
    }
}

// Gắn các tham số lọc nâng cao vào query string.
function appendDetailFilters(params: URLSearchParams, filters?: RoomDetailFilters) {
    if (!filters) return;
    if (filters.viTriTang != null) params.append('viTriTang', String(filters.viTriTang));
    if (filters.soNguoi != null) params.append('soNguoi', String(filters.soNguoi));
    if (filters.soXe != null) params.append('soXe', String(filters.soXe));
    if (filters.toilet) params.append('toilet', filters.toilet);
    if (filters.nuoiThuCung != null) params.append('nuoiThuCung', String(filters.nuoiThuCung));
    if (filters.nhanXeDien != null) params.append('nhanXeDien', String(filters.nhanXeDien));
    if (filters.chungChu != null) params.append('chungChu', String(filters.chungChu));
    if (filters.tienNghi && filters.tienNghi.length > 0) params.append('tienNghi', filters.tienNghi.join(','));
}

// Room API functions
export const roomApi = {
    // Get all rooms (non-paginated) - SAAS enabled
    getAllRooms: async (managerId?: number): Promise<ApiResponse<RoomResponse[]>> => {
        const currentManagerId = managerId ?? getCurrentManagerId();
        const url = currentManagerId ? `${API_BASE_URL}/all?managerId=${currentManagerId}` : `${API_BASE_URL}/all`;
        const response = await authenticatedFetch(url);
        if (!response.ok) {
        throw new Error('Failed to fetch rooms');
        }
        return response.json();
    },

    // Get all rooms with pagination - SAAS enabled
    getAllRoomsPaged: async (page: number = 0, size: number = 6, managerId?: number): Promise<ApiResponse<PagedResponse<RoomResponse>>> => {
        const currentManagerId = managerId ?? getCurrentManagerId();
        let url = `${API_BASE_URL}/all/paged?page=${page}&size=${size}`;
        if (currentManagerId) {
            url += `&managerId=${currentManagerId}`;
        }
        const response = await authenticatedFetch(url);
        if (!response.ok) {
        throw new Error('Failed to fetch paged rooms');
        }
        return response.json();
    },

    // Get all active rooms (non-paginated) - SAAS enabled
    getAllRoomsActive: async (managerId?: number): Promise<ApiResponse<RoomResponse[]>> => {
        const currentManagerId = managerId ?? getCurrentManagerId();
        const url = currentManagerId ? `${API_BASE_URL}/active?managerId=${currentManagerId}` : `${API_BASE_URL}/active`;
        const response = await authenticatedFetch(url);
        if (!response.ok) {
        throw new Error('Failed to fetch active rooms');
        }
        return response.json();
    },

    // Get all active rooms with pagination - SAAS enabled
    getAllRoomsActivePaged: async (page: number = 0, size: number = 6, managerId?: number): Promise<ApiResponse<PagedResponse<RoomResponse>>> => {
        const currentManagerId = managerId ?? getCurrentManagerId();
        let url = `${API_BASE_URL}/active/paged?page=${page}&size=${size}`;
        if (currentManagerId) {
            url += `&managerId=${currentManagerId}`;
        }
        const response = await authenticatedFetch(url);
        if (!response.ok) {
        throw new Error('Failed to fetch paged active rooms');
        }
        return response.json();
    },

    // Get room by ID
    getRoomById: async (id: number): Promise<ApiResponse<RoomResponse>> => {
        const response = await authenticatedFetch(`${API_BASE_URL}/${id}`);
        if (!response.ok) {
        throw new Error('Failed to fetch room');
        }
        return response.json();
    },

    // Get active room by ID
    getRoomActiveById: async (id: number): Promise<ApiResponse<RoomResponse>> => {
        const response = await authenticatedFetch(`${API_BASE_URL}/active/${id}`);
        if (!response.ok) {
        throw new Error('Failed to fetch active room');
        }
        return response.json();
    },

    // Create room
    createRoom: async (roomRequest: RoomRequest): Promise<ApiResponse<RoomResponse>> => {
        const response = await authenticatedFetch(`${API_BASE_URL}`, {
            method: 'POST',
            headers: getAuthHeaders(),
            body: JSON.stringify(roomRequest),
        });
        if (!response.ok) {
            throw new Error(await readErrorMessage(response, 'Failed to create room'));
        }
        return response.json();
    },

    // Update room
    updateRoom: async (id: number, roomRequest: RoomRequest): Promise<ApiResponse<RoomResponse>> => {
        const response = await authenticatedFetch(`${API_BASE_URL}/${id}`, {
        method: 'PUT',
        headers: getAuthHeaders(),
        body: JSON.stringify(roomRequest),
        });
        if (!response.ok) {
            throw new Error(await readErrorMessage(response, 'Failed to update room'));
        }
        return response.json();
    },

    // Delete room
    deleteRoom: async (id: number): Promise<ApiResponse<null> | { error: string }> => {
        try {
            const response = await authenticatedFetch(`${API_BASE_URL}/${id}`, {
            method: 'DELETE',
            });
            if (!response.ok) {
                // Try to get error message from response
                let errorMessage = 'Failed to delete room';
                try {
                    const errorData = await response.json();
                    // Check for different possible error response structures
                    errorMessage = errorData.message || errorData.data || errorData.error || errorMessage;
                } catch (e) {
                    // If response is not JSON, try to get text
                    try {
                        const textResponse = await response.text();
                        if (textResponse) {
                            errorMessage = textResponse;
                        } else {
                            errorMessage = `${errorMessage}: ${response.status} ${response.statusText}`;
                        }
                    } catch (textError) {
                        errorMessage = `${errorMessage}: ${response.status} ${response.statusText}`;
                    }
                }
                return { error: errorMessage };
            }
            return response.json();
        } catch (error) {
            return { error: error instanceof Error ? error.message : 'Unknown error occurred' };
        }
    },

    // Search rooms (non-paginated) - SAAS enabled
    searchRooms: async (searchTerm: string, managerId?: number): Promise<ApiResponse<RoomResponse[]>> => {
        const params = new URLSearchParams();
        if (searchTerm && typeof searchTerm === 'string' && searchTerm.trim()) {
            params.append('search', searchTerm.trim());
        }
        
        // Add manager filter for SAAS support
        const currentManagerId = managerId ?? getCurrentManagerId();
        if (currentManagerId) {
            params.append('managerId', currentManagerId.toString());
        }
        
        const response = await authenticatedFetch(`${API_BASE_URL}/search?${params.toString()}`);
        if (!response.ok) {
        throw new Error('Failed to search rooms');
        }
        return response.json();
    },

    // Search rooms with pagination - SAAS enabled
    searchRoomsPaged: async (
        searchTerm: string,
        page: number = 0,
        size: number = 6,
        managerId?: number,
        statusFilter?: string,
        detailFilters?: RoomDetailFilters
    ): Promise<ApiResponse<PagedResponse<RoomResponse>>> => {
        const params = new URLSearchParams();
        if (searchTerm && typeof searchTerm === 'string' && searchTerm.trim()) {
            params.append('search', searchTerm.trim());
        }
        if (statusFilter && typeof statusFilter === 'string' && statusFilter.trim()) {
            params.append('status', statusFilter.trim());
        }
        appendDetailFilters(params, detailFilters);
        params.append('page', page.toString());
        params.append('size', size.toString());
        
        // Add manager filter for SAAS support
        const currentManagerId = managerId ?? getCurrentManagerId();
        if (currentManagerId) {
            params.append('managerId', currentManagerId.toString());
        }
        
        const response = await authenticatedFetch(`${API_BASE_URL}/search/paged?${params.toString()}`);
        if (!response.ok) {
            throw new Error('Failed to search paged rooms');
        }
        return response.json();
    },

    // Import Excel
    importExcel: async (file: File): Promise<ApiResponse<null>> => {
        console.log('API: Starting import for file:', file.name, 'Size:', file.size);
        const formData = new FormData();
        formData.append('file', file);
        
        // For FormData uploads, we need to avoid setting Content-Type header
        // Let the browser set it automatically with proper boundary
        const token = getAuthToken();
        const headers: Record<string, string> = {};
        if (token) {
            headers['Authorization'] = `Bearer ${token}`;
        }
        
        const response = await fetch(`${API_BASE_URL}/import`, {
            method: 'POST',
            headers: headers, // Only auth header, no Content-Type for FormData
            body: formData,
        });
        
        if (!response.ok) {
            const errorText = await response.text();
            console.error('API: Error response:', errorText);
            throw new Error(`Failed to import Excel file: ${response.status} ${response.statusText}`);
        }
        
        const result = await response.json();
        console.log('API: Success response:', result);
        return result;
    },

    // Export Excel
    exportExcel: async (): Promise<Blob> => {
        const response = await authenticatedFetch(`${API_BASE_URL}/export`);
        if (!response.ok) {
        throw new Error('Failed to export Excel file');
        }
        return response.blob();
    },

    // Tenant Management Functions
    getRoomTenants: async (roomId: number): Promise<ApiResponse<any[]>> => {
        const response = await authenticatedFetch(`${API_BASE_URL}/${roomId}/tenants`);
        if (!response.ok) {
            throw new Error('Failed to fetch room tenants');
        }
        return response.json();
    },

    addTenantToRoom: async (roomId: number, tenantId: number, managerId: number): Promise<ApiResponse<any> | { error: string }> => {
        try {
            const response = await authenticatedFetch(`${API_BASE_URL}/${roomId}/tenants/${tenantId}?managerId=${managerId}`, {
                method: 'POST',
                headers: getAuthHeaders(),
            });
            if (!response.ok) {
                let errorMessage = 'Failed to add tenant to room';
                try {
                    const errorData = await response.json();
                    errorMessage = errorData.data || errorData.message || errorMessage;
                } catch (e) {
                    // If response is not JSON, use status text
                    errorMessage = `${errorMessage}: ${response.status} ${response.statusText}`;
                }
                return { error: errorMessage };
            }
            return response.json();
        } catch (error) {
            return { error: error instanceof Error ? error.message : 'Unknown error occurred' };
        }
    },

    removeTenantFromRoom: async (roomId: number, tenantId: number): Promise<ApiResponse<string> | { error: string }> => {
        try {
            const response = await authenticatedFetch(`${API_BASE_URL}/${roomId}/tenants/${tenantId}`, {
                method: 'DELETE',
                headers: getAuthHeaders(),
            });
            if (!response.ok) {
                let errorMessage = 'Failed to remove tenant from room';
                try {
                    const errorData = await response.json();
                    errorMessage = errorData.data || errorData.message || errorMessage;
                } catch (e) {
                    // If response is not JSON, use status text
                    errorMessage = `${errorMessage}: ${response.status} ${response.statusText}`;
                }
                return { error: errorMessage };
            }
            return response.json();
        } catch (error) {
            return { error: error instanceof Error ? error.message : 'Unknown error occurred' };
        }
    },
};

// Get available rooms for contract creation (rooms with 'phongTrong' status) - SAAS enabled
export async function getAvailableRoomsForContract(): Promise<{ status: string; message: string; data: RoomResponse[] | null }> {
    try {
        // Get current manager ID for SAAS filtering
        const managerId = getCurrentManagerId();
        let url = `${API_BASE_URL}/search?trangThai=phongTrong`;
        
        if (managerId) {
            url += `&managerId=${managerId}`;
        }
        
        const response = await authenticatedFetch(url)
        
        if (!response.ok) {
            throw new Error(`HTTP error! status: ${response.status}`)
        }
        
        const result = await response.json()
        
        if (result.message === 'success' && result.data) {
            return {
                status: 'success',
                message: 'Available rooms fetched successfully',
                data: result.data
            }
        }
        
        return {
            status: 'error',
            message: 'Failed to fetch available rooms',
            data: null
        }
    } catch (error) {
        console.error('Error fetching available rooms:', error)
        return {
            status: 'error',
            message: error instanceof Error ? error.message : 'Failed to fetch available rooms',
            data: null
        }
    }
}

// Convenience methods for current user's manager scope (SAAS-friendly)
export const currentManagerRoomApi = {
    // Get all rooms for current manager
    getAllRooms: () => roomApi.getAllRooms(),
    getAllRoomsPaged: (page?: number, size?: number) => roomApi.getAllRoomsPaged(page, size),
    getAllRoomsActive: () => roomApi.getAllRoomsActive(),
    getAllRoomsActivePaged: (page?: number, size?: number) => roomApi.getAllRoomsActivePaged(page, size),
    
    // Search rooms for current manager
    searchRooms: (searchTerm: string) => roomApi.searchRooms(searchTerm),
    
    searchRoomsPaged: (searchTerm: string, page?: number, size?: number) => roomApi.searchRoomsPaged(searchTerm, page, size),
};

// ---------------------------------------------------------------------------
// Danh mục tiện nghi
// ---------------------------------------------------------------------------
export const amenityApi = {
    list: async (): Promise<Amenity[]> => {
        const response = await authenticatedFetch(`${API_BASE_URL}/amenities`);
        if (!response.ok) {
            throw new Error(await readErrorMessage(response, 'Failed to fetch amenities'));
        }
        const body: ApiResponse<Amenity[]> = await response.json();
        return body.data ?? [];
    },

    create: async (tenTienNghi: string): Promise<Amenity> => {
        const response = await authenticatedFetch(`${API_BASE_URL}/amenities`, {
            method: 'POST',
            headers: getAuthHeaders(),
            body: JSON.stringify({ tenTienNghi }),
        });
        if (!response.ok) {
            throw new Error(await readErrorMessage(response, 'Failed to create amenity'));
        }
        const body: ApiResponse<Amenity> = await response.json();
        return body.data;
    },

    remove: async (id: number): Promise<void> => {
        const response = await authenticatedFetch(`${API_BASE_URL}/amenities/${id}`, {
            method: 'DELETE',
        });
        if (!response.ok) {
            throw new Error(await readErrorMessage(response, 'Failed to delete amenity'));
        }
    },
};

// ---------------------------------------------------------------------------
// Hình ảnh phòng (Cloudinary)
// ---------------------------------------------------------------------------
export const ROOM_IMAGE_MAX_BYTES = 5 * 1024 * 1024;
export const ROOM_IMAGE_MAX_COUNT = 10;
export const ROOM_IMAGE_ACCEPT = 'image/jpeg,image/png,image/webp,image/gif';

export const roomImageApi = {
    list: async (roomId: number): Promise<RoomImage[]> => {
        const response = await authenticatedFetch(`${API_BASE_URL}/${roomId}/images`);
        if (!response.ok) {
            throw new Error(await readErrorMessage(response, 'Failed to fetch room images'));
        }
        const body: ApiResponse<RoomImage[]> = await response.json();
        return body.data ?? [];
    },

    // Gửi một ảnh mỗi lần để mỗi request nhỏ và báo lỗi được theo từng file.
    upload: async (roomId: number, file: File): Promise<RoomImage[]> => {
        const formData = new FormData();
        formData.append('file', file);
        // FormData: không đặt Content-Type để trình duyệt tự thêm boundary.
        const token = getAuthToken();
        const response = await fetch(`${API_BASE_URL}/${roomId}/images`, {
            method: 'POST',
            headers: token ? { Authorization: `Bearer ${token}` } : undefined,
            body: formData,
        });
        if (!response.ok) {
            throw new Error(await readErrorMessage(response, `Failed to upload ${file.name}`));
        }
        const body: ApiResponse<RoomImage[]> = await response.json();
        return body.data ?? [];
    },

    remove: async (roomId: number, imageId: number): Promise<RoomImage[]> => {
        const response = await authenticatedFetch(`${API_BASE_URL}/${roomId}/images/${imageId}`, {
            method: 'DELETE',
        });
        if (!response.ok) {
            throw new Error(await readErrorMessage(response, 'Failed to delete image'));
        }
        const body: ApiResponse<RoomImage[]> = await response.json();
        return body.data ?? [];
    },

    setCover: async (roomId: number, imageId: number): Promise<RoomImage[]> => {
        const response = await authenticatedFetch(`${API_BASE_URL}/${roomId}/images/${imageId}/cover`, {
            method: 'PUT',
        });
        if (!response.ok) {
            throw new Error(await readErrorMessage(response, 'Failed to set cover image'));
        }
        const body: ApiResponse<RoomImage[]> = await response.json();
        return body.data ?? [];
    },
};

// URL ảnh thu nhỏ của Cloudinary (cắt vừa khung, tự chọn định dạng/chất lượng).
export function cloudinaryThumb(url: string, width: number, height: number): string {
    const marker = '/image/upload/';
    const index = url.indexOf(marker);
    if (!url.includes('res.cloudinary.com') || index < 0) return url;
    const transform = `c_fill,w_${width},h_${height},q_auto,f_auto/`;
    return url.slice(0, index + marker.length) + transform + url.slice(index + marker.length);
}
