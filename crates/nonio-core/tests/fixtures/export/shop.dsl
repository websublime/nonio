workspace "Which screens call which API handlers?" "Exported by nonio from a checked map; tags say what proves each part." {
    model {
        shopper = person "Shopper" "Someone who buys from the shop." {
            tags "nonio:text"
        }
        stripe = softwareSystem "Stripe" "" {
            tags "External" "nonio:text"
        }
        resend = softwareSystem "Resend" "" {
            tags "External" "nonio:text"
        }
        disk = softwareSystem "Disk" "" {
            tags "External" "nonio:text"
        }
        stock_host = softwareSystem "Stock by name" "" {
            tags "External" "nonio:text"
        }
        system_apps = softwareSystem "Applications" {
            k_web = container "Web app" "" "Vue" {
                tags "nonio:text"
            }
            k_api = container "API" "Takes orders and invoices, and keeps them in the 'orders' table." "Spring Boot" {
                tags "nonio:text"
            }
            k_next = container "Stock" "" "Next.js" {
                tags "nonio:text"
            }
            k_stock = container "Stock service" "" "" {
                tags "nonio:text"
            }
            k_nuxt = container "Cart" "" "Nuxt" {
                tags "nonio:text"
            }
            k_config = container "Cart settings" "" "" {
                tags "nonio:text"
            }
        }
        system_data = softwareSystem "Data" {
            k_db = container "Database" "" "Postgres" {
                tags "Database" "nonio:text"
            }
            k_cache = container "Cache" "" "Redis" {
                tags "Database" "nonio:text"
            }
        }
        k_web -> k_api "JSON/HTTP" {
            tags "nonio:fact"
        }
        k_next -> k_api "JSON/HTTP" {
            tags "nonio:fact"
        }
        k_stock -> k_db "SQL" {
            tags "nonio:fact"
        }
        k_next -> k_db "SQL" {
            tags "nonio:fact"
        }
        k_api -> k_db "SQL" {
            tags "nonio:fact"
        }
        shopper -> k_web "browses orders" {
            tags "nonio:text"
        }
        k_api -> stripe "HTTPS" {
            tags "nonio:fact"
        }
        k_next -> resend "SDK" {
            tags "nonio:fact"
        }
    }
    views {
        container system_apps "system_apps_containers" {
            include *
            autolayout lr
        }
        container system_data "system_data_containers" {
            include *
            autolayout lr
        }
        styles {
            element "Database" {
                shape cylinder
            }
            relationship "nonio:text" {
                style dashed
            }
        }
    }
}
