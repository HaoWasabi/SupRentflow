import { create } from "zustand";
import { workspaceApi, type WorkspaceMe } from "@/module/QuanLyWorkspace/api/workspace-api";

// Quyền hiện tại của người dùng, chỉ dùng để ẩn/hiện giao diện.
// KHÔNG phải biện pháp bảo mật: backend kiểm tra quyền ở mọi request, kể cả khi giao diện bị sửa.
// Dữ liệu không lưu vào storage; được tải lại khi đổi trang / quay lại tab để phản ánh việc đổi vai trò.

interface PermissionState {
    me: WorkspaceMe | null;
    loaded: boolean;
    loading: boolean;
    refresh: () => Promise<void>;
    clear: () => void;
}

const REFRESH_INTERVAL_MS = 30_000;
let lastFetch = 0;

export const usePermissionStore = create<PermissionState>()((set, get) => ({
    me: null,
    loaded: false,
    loading: false,
    refresh: async () => {
        if (typeof window === "undefined" || get().loading) return;
        if (!localStorage.getItem("accessToken")) {
            set({ me: null, loaded: true });
            return;
        }
        set({ loading: true });
        try {
            const me = await workspaceApi.me();
            set({ me, loaded: true, loading: false });
        } catch {
            // Lỗi (401/403/mạng): coi như không có quyền nào; backend vẫn là nơi quyết định.
            set({ me: null, loaded: true, loading: false });
        } finally {
            lastFetch = Date.now();
        }
    },
    clear: () => set({ me: null, loaded: false }),
}));

/** Tải lại quyền nếu dữ liệu đã cũ (dùng khi đổi trang hoặc tab được focus lại). */
export function refreshPermissionsIfStale() {
    const { loaded, me } = usePermissionStore.getState();
    const hasToken = typeof window !== "undefined" && !!localStorage.getItem("accessToken");
    if (!loaded || (hasToken && !me) || Date.now() - lastFetch > REFRESH_INTERVAL_MS) {
        void usePermissionStore.getState().refresh();
    }
}

/** `true` nếu có TẤT CẢ quyền đã liệt kê. Khi chưa tải xong trả `false` (ẩn trước, hiện sau). */
export function useCan(...permissions: string[]): boolean {
    const me = usePermissionStore((s) => s.me);
    if (!me) return false;
    if (me.role.isOwner) return true;
    return permissions.every((p) => me.permissions.includes(p));
}

/** `true` nếu có ÍT NHẤT MỘT quyền. */
export function useCanAny(...permissions: string[]): boolean {
    const me = usePermissionStore((s) => s.me);
    if (!me) return false;
    if (me.role.isOwner) return true;
    return permissions.some((p) => me.permissions.includes(p));
}

export function useIsOwner(): boolean {
    return usePermissionStore((s) => !!s.me?.role.isOwner);
}
