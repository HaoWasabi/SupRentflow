"use client"

import { useEffect } from "react";
import { usePathname } from "next/navigation";
import { ShieldOff } from "lucide-react";
import { Header } from "./header";
import { Sidebar } from "./sidebar";
import { findNavItem } from "./nav-items";
import { EmptyState } from "./states";
import PageLoader from "./page-loader";
import ChatbotFloatingButton from "../module/ChatbotAI/components/chatbot-floating-button";
import { refreshPermissionsIfStale, usePermissionStore } from "@/zustand/permission-store";
import { useLanguageStore } from "@/zustand/language-tranlator";

/**
 * Chặn trang khi thiếu quyền (người dùng gõ thẳng URL). Quyền cần của mỗi trang lấy từ `navigation`
 * (`anyPermission`). Chỉ để trải nghiệm: backend vẫn kiểm tra quyền ở mọi request.
 */
function PageGuard({ children }: { children: React.ReactNode }) {
    const pathname = usePathname();
    const { language } = useLanguageStore();
    const me = usePermissionStore((s) => s.me);
    const loaded = usePermissionStore((s) => s.loaded);
    const required = findNavItem(pathname)?.anyPermission;

    useEffect(() => {
        refreshPermissionsIfStale();
    }, [pathname]);

    if (!required || required.length === 0) return <>{children}</>;
    if (!me && !loaded) return <PageLoader />;
    const allowed = !!me && (me.role.isOwner || required.some((p) => me.permissions.includes(p)));
    if (allowed) return <>{children}</>;
    return (
        <EmptyState
            className="py-24"
            icon={ShieldOff}
            title={language === "vi" ? "Bạn không có quyền truy cập trang này" : "You do not have access to this page"}
            description={language === "vi"
                ? "Liên hệ chủ trọ nếu bạn cần được cấp quyền."
                : "Ask the landlord to grant you access."}
        />
    );
}

function MainLayout({children}: {children: React.ReactNode}) {
    return (
        <div className="flex">
            <Sidebar />

            <main className="flex-1 min-w-0 lg:pl-64">
                <Header />
                <PageGuard>{children}</PageGuard>
            </main>

            {/* Chatbot AI Assistant - Global Access */}
            <ChatbotFloatingButton />
        </div>
    );
}

export default MainLayout;
