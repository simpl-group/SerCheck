-- MySQL dump 10.13  Distrib 8.0.27, for Linux (x86_64)
--
-- Host: 127.0.0.1    Database: testdb
-- ------------------------------------------------------
-- Server version	5.7.25-TiDB-v5.4.0-alpha-311-g28446605c

/*!40101 SET @OLD_CHARACTER_SET_CLIENT=@@CHARACTER_SET_CLIENT */;
/*!40101 SET @OLD_CHARACTER_SET_RESULTS=@@CHARACTER_SET_RESULTS */;
/*!40101 SET @OLD_COLLATION_CONNECTION=@@COLLATION_CONNECTION */;
/*!50503 SET NAMES utf8mb4 */;
/*!40103 SET @OLD_TIME_ZONE=@@TIME_ZONE */;
/*!40103 SET TIME_ZONE='+00:00' */;
/*!40014 SET @OLD_UNIQUE_CHECKS=@@UNIQUE_CHECKS, UNIQUE_CHECKS=0 */;
/*!40014 SET @OLD_FOREIGN_KEY_CHECKS=@@FOREIGN_KEY_CHECKS, FOREIGN_KEY_CHECKS=0 */;
/*!40101 SET @OLD_SQL_MODE=@@SQL_MODE, SQL_MODE='NO_AUTO_VALUE_ON_ZERO' */;
/*!40111 SET @OLD_SQL_NOTES=@@SQL_NOTES, SQL_NOTES=0 */;

--
-- Temporary view structure for view `t__z4n6d`
--

DROP TABLE IF EXISTS `t__z4n6d`;
/*!50001 DROP VIEW IF EXISTS `t__z4n6d`*/;
SET @saved_cs_client     = @@character_set_client;
/*!50503 SET character_set_client = utf8mb4 */;
/*!50001 CREATE VIEW `t__z4n6d` AS SELECT 
 1 AS `c0`,
 1 AS `c1`,
 1 AS `c2`*/;
SET character_set_client = @saved_cs_client;

--
-- Table structure for table `t_c8q7v`
--

DROP TABLE IF EXISTS `t_c8q7v`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!50503 SET character_set_client = utf8mb4 */;
CREATE TABLE `t_c8q7v` (
  `c_k7xpkb` int(11) NOT NULL,
  `c_dtrsfb` int(11) DEFAULT NULL,
  `c_6lky1b` double DEFAULT NULL,
  `c_k5wp2c` text DEFAULT NULL,
  `c_irb2h` text DEFAULT NULL,
  `c_oyq8g` text DEFAULT NULL,
  PRIMARY KEY (`c_k7xpkb`) /*T![clustered_index] CLUSTERED */
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_bin;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Dumping data for table `t_c8q7v`
--

LOCK TABLES `t_c8q7v` WRITE;
/*!40000 ALTER TABLE `t_c8q7v` DISABLE KEYS */;
INSERT INTO `t_c8q7v` VALUES (21,5,37.1,'_yijb','sbu_g','qq_ood'),(23,52,43.73,'szhkyd','6_udpc','gxsnt'),(28,14,75.93,'hpmbvd','_j_be','anyhqd'),(53,64,41.34,'ox8bx','a07rcd','agiuad'),(57,8,25.41,'temvtd',NULL,NULL),(73,34,NULL,NULL,'h5mvid','jkbqqb'),(93,64,3.39,'i6fqp','3puhn','j4y4xd'),(95,45,8.3,'l3ypld','sp0vkc','u84k6d');
/*!40000 ALTER TABLE `t_c8q7v` ENABLE KEYS */;
UNLOCK TABLES;

--
-- Table structure for table `t_dpjl2b`
--

DROP TABLE IF EXISTS `t_dpjl2b`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!50503 SET character_set_client = utf8mb4 */;
CREATE TABLE `t_dpjl2b` (
  `c_l4g6hb` int(11) NOT NULL,
  `c_0eminb` int(11) DEFAULT NULL,
  `c_vtks` text DEFAULT NULL,
  `c_p9bwuc` int(11) DEFAULT NULL,
  `c_hev4cb` double DEFAULT NULL,
  `c_bels2d` double NOT NULL,
  `c_wdjczb` int(11) DEFAULT NULL,
  `c_3hebuc` double DEFAULT NULL,
  PRIMARY KEY (`c_bels2d`,`c_l4g6hb`) /*T![clustered_index] NONCLUSTERED */
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_bin;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Dumping data for table `t_dpjl2b`
--

LOCK TABLES `t_dpjl2b` WRITE;
/*!40000 ALTER TABLE `t_dpjl2b` DISABLE KEYS */;
INSERT INTO `t_dpjl2b` VALUES (35,18,'ytuhvb',63,53.33,42.42,90,12.59),(71,3,'qqoemd',66,69.2,90.32,957,53.61),(87,48,'rktfn',83,57.16,24.32,55,97.6),(37,7,'6bniyc',14,NULL,85.54,20,96.93),(79,54,'7wg9vd',20,97.9,6.49,6,19.65),(65,30,'7r0lf',7,31.14,14.45,32,34.8),(19,96,'eqbsdd',3854,22.77,2.13,6,62.18),(94,56,'1slrmd',26,81.3,25.69,100,55.32),(67,38,'7ply3d',89,13.18,59.64,2,35.66),(77,72,'ec8fsb',8,12.97,54.78,72,77.53),(-29,74,'yo_2bb',149,38.1,29.19,57,30.82);
/*!40000 ALTER TABLE `t_dpjl2b` ENABLE KEYS */;
UNLOCK TABLES;

--
-- Temporary view structure for view `t_oc6jub`
--

DROP TABLE IF EXISTS `t_oc6jub`;
/*!50001 DROP VIEW IF EXISTS `t_oc6jub`*/;
SET @saved_cs_client     = @@character_set_client;
/*!50503 SET character_set_client = utf8mb4 */;
/*!50001 CREATE VIEW `t_oc6jub` AS SELECT 
 1 AS `c0`,
 1 AS `c1`*/;
SET character_set_client = @saved_cs_client;

--
-- Temporary view structure for view `t_oydpf`
--

DROP TABLE IF EXISTS `t_oydpf`;
/*!50001 DROP VIEW IF EXISTS `t_oydpf`*/;
SET @saved_cs_client     = @@character_set_client;
/*!50503 SET character_set_client = utf8mb4 */;
/*!50001 CREATE VIEW `t_oydpf` AS SELECT 
 1 AS `c0`,
 1 AS `c1`,
 1 AS `c2`,
 1 AS `c3`,
 1 AS `c4`,
 1 AS `c5`,
 1 AS `c6`,
 1 AS `c7`,
 1 AS `c8`,
 1 AS `c9`*/;
SET character_set_client = @saved_cs_client;

--
-- Temporary view structure for view `t_ragkdc`
--

DROP TABLE IF EXISTS `t_ragkdc`;
/*!50001 DROP VIEW IF EXISTS `t_ragkdc`*/;
SET @saved_cs_client     = @@character_set_client;
/*!50503 SET character_set_client = utf8mb4 */;
/*!50001 CREATE VIEW `t_ragkdc` AS SELECT 
 1 AS `c0`,
 1 AS `c1`,
 1 AS `c2`*/;
SET character_set_client = @saved_cs_client;

--
-- Final view structure for view `t__z4n6d`
--

/*!50001 DROP VIEW IF EXISTS `t__z4n6d`*/;
/*!50001 SET @saved_cs_client          = @@character_set_client */;
/*!50001 SET @saved_cs_results         = @@character_set_results */;
/*!50001 SET @saved_col_connection     = @@collation_connection */;
/*!50001 SET character_set_client      = utf8mb4 */;
/*!50001 SET character_set_results     = utf8mb4 */;
/*!50001 SET collation_connection      = utf8mb4_0900_ai_ci */;
/*!50001 CREATE ALGORITHM=UNDEFINED DEFINER=`root`@`%` SQL SECURITY DEFINER VIEW `t__z4n6d` (`c0`, `c1`, `c2`) AS SELECT `subq_0`.`c3` AS `c0`,`subq_0`.`c2` AS `c1`,`subq_0`.`c2` AS `c2` FROM (SELECT COUNT(`ref_2`.`c9`) AS `c0`,SUM(`ref_2`.`c3`) AS `c1`,MIN(`ref_1`.`c_k7xpkb`) AS `c2`,`ref_2`.`c2` AS `c3` FROM (`testdb`.`t_ragkdc` AS `ref_0` JOIN `testdb`.`t_c8q7v` AS `ref_1`) JOIN `testdb`.`t_oydpf` AS `ref_2` WHERE CASE WHEN 0!=0 THEN `ref_0`.`c2` ELSE `ref_0`.`c2` END IS NOT NULL GROUP BY `ref_2`.`c2`) AS `subq_0` WHERE `subq_0`.`c1` IN (SELECT `ref_3`.`c_6lky1b` AS `c0` FROM `testdb`.`t_c8q7v` AS `ref_3` WHERE `ref_3`.`c_dtrsfb`>=`ref_3`.`c_dtrsfb`) */;
/*!50001 SET character_set_client      = @saved_cs_client */;
/*!50001 SET character_set_results     = @saved_cs_results */;
/*!50001 SET collation_connection      = @saved_col_connection */;

--
-- Final view structure for view `t_oc6jub`
--

/*!50001 DROP VIEW IF EXISTS `t_oc6jub`*/;
/*!50001 SET @saved_cs_client          = @@character_set_client */;
/*!50001 SET @saved_cs_results         = @@character_set_results */;
/*!50001 SET @saved_col_connection     = @@collation_connection */;
/*!50001 SET character_set_client      = utf8mb4 */;
/*!50001 SET character_set_results     = utf8mb4 */;
/*!50001 SET collation_connection      = utf8mb4_0900_ai_ci */;
/*!50001 CREATE ALGORITHM=UNDEFINED DEFINER=`root`@`%` SQL SECURITY DEFINER VIEW `t_oc6jub` (`c0`, `c1`) AS SELECT ABS(`ref_1`.`c_hev4cb`) AS `c0`,`ref_1`.`c_hev4cb` AS `c1` FROM (`testdb`.`t_c8q7v` AS `ref_0` LEFT JOIN (`testdb`.`t_dpjl2b` AS `ref_1` JOIN `testdb`.`t_c8q7v` AS `ref_2`) ON (`ref_0`.`c_k5wp2c`=`ref_1`.`c_vtks`)) JOIN `testdb`.`t_dpjl2b` AS `ref_3` WHERE ((`ref_1`.`c_l4g6hb`=`ref_1`.`c_l4g6hb`) IS NULL) OR (`ref_0`.`c_dtrsfb`<(SELECT `ref_3`.`c_0eminb` AS `c0` FROM `testdb`.`t_dpjl2b` AS `ref_4` WHERE `ref_1`.`c_p9bwuc`>`ref_3`.`c_l4g6hb`)) */;
/*!50001 SET character_set_client      = @saved_cs_client */;
/*!50001 SET character_set_results     = @saved_cs_results */;
/*!50001 SET collation_connection      = @saved_col_connection */;

--
-- Final view structure for view `t_oydpf`
--

/*!50001 DROP VIEW IF EXISTS `t_oydpf`*/;
/*!50001 SET @saved_cs_client          = @@character_set_client */;
/*!50001 SET @saved_cs_results         = @@character_set_results */;
/*!50001 SET @saved_col_connection     = @@collation_connection */;
/*!50001 SET character_set_client      = utf8mb4 */;
/*!50001 SET character_set_results     = utf8mb4 */;
/*!50001 SET collation_connection      = utf8mb4_0900_ai_ci */;
/*!50001 CREATE ALGORITHM=UNDEFINED DEFINER=`root`@`%` SQL SECURITY DEFINER VIEW `t_oydpf` (`c0`, `c1`, `c2`, `c3`, `c4`, `c5`, `c6`, `c7`, `c8`, `c9`) AS SELECT `ref_0`.`c0` AS `c0`,LAST_VALUE(CASE WHEN `ref_0`.`c0`=(SELECT `ref_0`.`c0` AS `c0` FROM `testdb`.`t_c8q7v` AS `ref_6` WHERE `ref_6`.`c_dtrsfb`=`ref_6`.`c_k7xpkb`) THEN _UTF8MB4'ysnkxc' ELSE _UTF8MB4'or6b_d' END) OVER (PARTITION BY `ref_0`.`c0` ORDER BY `ref_0`.`c1`) AS `c1`,(LENGTH(COALESCE(NULL, _UTF8MB4'63_ird'))*CASE WHEN CASE WHEN `ref_0`.`c0`<=(SELECT `ref_7`.`c0` AS `c0` FROM `testdb`.`t_oc6jub` AS `ref_7` WHERE 20>43 AND EXISTS (SELECT `ref_7`.`c1` AS `c0` FROM `testdb`.`t_oc6jub` AS `ref_8` WHERE EXISTS (SELECT `ref_9`.`c_k7xpkb` AS `c0`,`ref_8`.`c1` AS `c1`,`ref_7`.`c1` AS `c2`,`ref_8`.`c1` AS `c3` FROM `testdb`.`t_c8q7v` AS `ref_9` WHERE `ref_9`.`c_k5wp2c` IS NOT NULL)) AND 2>57) THEN _UTF8MB4'z9m8s' ELSE _UTF8MB4'6y_4ud' END NOT LIKE _UTF8MB4'ozyr_' THEN (23>>LENGTH(_UTF8MB4'hqacs')) ELSE (CASE WHEN 33<=2 THEN 59 ELSE 10 END%CASE WHEN _UTF8MB4'bsqp_c' LIKE _UTF8MB4'_180e%' THEN 96 ELSE 22 END) END) AS `c2`,`ref_0`.`c1` AS `c3`,`ref_0`.`c0` AS `c4`,NULLIF(`ref_0`.`c0`, `ref_0`.`c0`) AS `c5`,`ref_0`.`c1` AS `c6`,COALESCE(CASE WHEN `ref_0`.`c0`<=(SELECT 60.17 AS `c0` FROM `testdb`.`t_dpjl2b` AS `ref_10` JOIN `testdb`.`t_oc6jub` AS `ref_11` WHERE EXISTS (SELECT `ref_12`.`c1` AS `c0`,`ref_12`.`c0` AS `c1` FROM `testdb`.`t_oc6jub` AS `ref_12` WHERE `ref_10`.`c_l4g6hb` BETWEEN `ref_10`.`c_wdjczb` AND `ref_10`.`c_0eminb`)) THEN `ref_0`.`c1` ELSE `ref_0`.`c1` END, `ref_0`.`c1`) AS `c7`,`ref_0`.`c0` AS `c8`,`ref_0`.`c1` AS `c9` FROM `testdb`.`t_oc6jub` AS `ref_0` WHERE `ref_0`.`c1` NOT IN (SELECT DISTINCT `ref_1`.`c1` AS `c0` FROM `testdb`.`t_oc6jub` AS `ref_1` WHERE `ref_1`.`c1`=(SELECT `ref_1`.`c1` AS `c0` FROM `testdb`.`t_oc6jub` AS `ref_2` WHERE `ref_1`.`c0`<(SELECT `ref_2`.`c0` AS `c0` FROM `testdb`.`t_dpjl2b` AS `ref_3` WHERE 4 NOT IN (SELECT 99 AS `c0` FROM `testdb`.`t_oc6jub` AS `ref_4` WHERE `ref_4`.`c0` IS NOT NULL) OR `ref_3`.`c_0eminb` BETWEEN `ref_3`.`c_0eminb` AND 76 UNION SELECT `ref_5`.`c_6lky1b` AS `c0` FROM `testdb`.`t_c8q7v` AS `ref_5` WHERE `ref_5`.`c_k7xpkb`!=`ref_5`.`c_dtrsfb`))) */;
/*!50001 SET character_set_client      = @saved_cs_client */;
/*!50001 SET character_set_results     = @saved_cs_results */;
/*!50001 SET collation_connection      = @saved_col_connection */;

--
-- Final view structure for view `t_ragkdc`
--

/*!50001 DROP VIEW IF EXISTS `t_ragkdc`*/;
/*!50001 SET @saved_cs_client          = @@character_set_client */;
/*!50001 SET @saved_cs_results         = @@character_set_results */;
/*!50001 SET @saved_col_connection     = @@collation_connection */;
/*!50001 SET character_set_client      = utf8mb4 */;
/*!50001 SET character_set_results     = utf8mb4 */;
/*!50001 SET collation_connection      = utf8mb4_0900_ai_ci */;
/*!50001 CREATE ALGORITHM=UNDEFINED DEFINER=`root`@`%` SQL SECURITY DEFINER VIEW `t_ragkdc` (`c0`, `c1`, `c2`) AS SELECT `subq_0`.`c0` AS `c0`,(50<<CASE WHEN ((_UTF8MB4'jwzs3' NOT LIKE _UTF8MB4'd6i_2') OR (7!=75)) OR (79!=31) THEN 4 ELSE COALESCE((97+89), COALESCE(52, 57)) END) AS `c1`,UPPER(NULLIF(COALESCE(CASE WHEN 95<=49 THEN _UTF8MB4'r5a2zb' ELSE _UTF8MB4'_2zbfd' END, CASE WHEN `ref_1`.`c0` IS NOT NULL THEN _UTF8MB4'06qmkd' ELSE _UTF8MB4'ihmctc' END), (_UTF8MB4'73vzmd' OR _UTF8MB4'jctbw'))) AS `c2` FROM (`testdb`.`t_oc6jub` AS `ref_0` JOIN `testdb`.`t_oc6jub` AS `ref_1` ON (`ref_0`.`c1`=`ref_1`.`c0`)) JOIN (SELECT DISTINCT `ref_2`.`c1` AS `c0`,`ref_2`.`c0` AS `c1`,`ref_2`.`c1` AS `c2` FROM `testdb`.`t_oc6jub` AS `ref_2` WHERE `ref_2`.`c1` IS NULL WINDOW `w_ed9cvb` AS (PARTITION BY `ref_2`.`c1` ORDER BY `ref_2`.`c0`) ORDER BY `c0`,`c1`,`c2`) AS `subq_0` ON (`ref_1`.`c1`=`subq_0`.`c0`) WHERE (50 BETWEEN COALESCE(18, 56) AND COALESCE(91, INSTR(_UTF8MB4'ai_zfc', _UTF8MB4's_cg5'))) AND (`ref_1`.`c1` NOT IN (SELECT `ref_3`.`c4` AS `c0` FROM (`testdb`.`t_oydpf` AS `ref_3` LEFT JOIN `testdb`.`t_c8q7v` AS `ref_4` ON (`ref_3`.`c8`=`ref_4`.`c_6lky1b`)) JOIN `testdb`.`t_oc6jub` AS `ref_5` WHERE `ref_4`.`c_k7xpkb`<`ref_4`.`c_dtrsfb` WINDOW `w_scedab` AS (PARTITION BY `ref_5`.`c1` ORDER BY `ref_4`.`c_oyq8g`))) AND EXISTS (SELECT `ref_1`.`c0` AS `c0`,`ref_7`.`c_oyq8g` AS `c1`,`ref_6`.`c5` AS `c2`,`ref_6`.`c4` AS `c3`,`ref_7`.`c_irb2h` AS `c4`,`ref_6`.`c9` AS `c5`,`ref_7`.`c_6lky1b` AS `c6`,`subq_0`.`c2` AS `c7`,`ref_7`.`c_oyq8g` AS `c8`,`ref_7`.`c_k7xpkb` AS `c9` FROM `testdb`.`t_oydpf` AS `ref_6` JOIN `testdb`.`t_c8q7v` AS `ref_7` ON (`ref_6`.`c9`=`ref_7`.`c_6lky1b`) WHERE `ref_7`.`c_dtrsfb` BETWEEN `ref_7`.`c_k7xpkb` AND 62) */;
/*!50001 SET character_set_client      = @saved_cs_client */;
/*!50001 SET character_set_results     = @saved_cs_results */;
/*!50001 SET collation_connection      = @saved_col_connection */;
/*!40103 SET TIME_ZONE=@OLD_TIME_ZONE */;

/*!40101 SET SQL_MODE=@OLD_SQL_MODE */;
/*!40014 SET FOREIGN_KEY_CHECKS=@OLD_FOREIGN_KEY_CHECKS */;
/*!40014 SET UNIQUE_CHECKS=@OLD_UNIQUE_CHECKS */;
/*!40101 SET CHARACTER_SET_CLIENT=@OLD_CHARACTER_SET_CLIENT */;
/*!40101 SET CHARACTER_SET_RESULTS=@OLD_CHARACTER_SET_RESULTS */;
/*!40101 SET COLLATION_CONNECTION=@OLD_COLLATION_CONNECTION */;
/*!40111 SET SQL_NOTES=@OLD_SQL_NOTES */;

-- Dump completed on 2021-12-05 17:58:34
